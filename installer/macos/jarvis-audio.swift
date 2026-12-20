// jarvis-audio: records one audio track for Jarvis on macOS and writes it to stdout as 16 kHz mono 16-bit PCM.
//   jarvis-audio mic      the default microphone
//   jarvis-audio system   the sound the computer plays (ScreenCaptureKit, macOS 13 or later)
// Problems go to stderr as one line "<code>: <details>", read by recorder.js. It stops when killed or when stdout closes.
import AVFoundation
import CoreGraphics
import CoreMedia
import Foundation
import ScreenCaptureKit
import Speech

let rate = 16000.0
let outFormat = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate, channels: 1, interleaved: true)!
let out = FileHandle.standardOutput

func fail(_ code: String, _ detail: String = "") -> Never {
    let line = code + (detail.isEmpty ? "" : ": " + detail) + "\n"
    FileHandle.standardError.write(line.data(using: .utf8)!)
    exit(1)
}

func emit(_ buffer: AVAudioPCMBuffer) {
    guard let p = buffer.int16ChannelData, buffer.frameLength > 0 else { return }
    let data = Data(bytes: p[0], count: Int(buffer.frameLength) * 2)
    // Jarvis has stopped listening: nothing left to do.
    do { try out.write(contentsOf: data) } catch { exit(0) }
}

final class Resampler {
    private var converter: AVAudioConverter?
    private var inFormat: AVAudioFormat?

    func push(_ input: AVAudioPCMBuffer) {
        if converter == nil || inFormat != input.format {
            inFormat = input.format
            converter = AVAudioConverter(from: input.format, to: outFormat)
        }
        guard let converter = converter, input.frameLength > 0 else { return }
        let capacity = AVAudioFrameCount(Double(input.frameLength) * rate / input.format.sampleRate) + 64
        guard let output = AVAudioPCMBuffer(pcmFormat: outFormat, frameCapacity: capacity) else { return }
        var given = false
        var error: NSError?
        _ = converter.convert(to: output, error: &error) { _, status in
            if given {
                status.pointee = .noDataNow
                return nil
            }
            given = true
            status.pointee = .haveData
            return input
        }
        if error == nil { emit(output) }
    }
}

// MARK: microphone

let engine = AVAudioEngine()
let micResampler = Resampler()

func startMic() {
    let input = engine.inputNode
    let format = input.outputFormat(forBus: 0)
    if format.sampleRate == 0 || format.channelCount == 0 { fail("no-microphone") }
    input.installTap(onBus: 0, bufferSize: 4096, format: format) { buffer, _ in micResampler.push(buffer) }
    do { try engine.start() } catch { fail("microphone", error.localizedDescription) }
}

func recordMic() {
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .authorized:
        startMic()
    case .notDetermined:
        AVCaptureDevice.requestAccess(for: .audio) { granted in
            if !granted { fail("permission-microphone") }
            DispatchQueue.main.async { startMic() }
        }
    default:
        fail("permission-microphone")
    }
}

// MARK: computer sound

func pcmBuffer(_ sample: CMSampleBuffer) -> AVAudioPCMBuffer? {
    guard let desc = CMSampleBufferGetFormatDescription(sample),
          let asbd = CMAudioFormatDescriptionGetStreamBasicDescription(desc),
          let format = AVAudioFormat(streamDescription: asbd) else { return nil }
    let frames = AVAudioFrameCount(CMSampleBufferGetNumSamples(sample))
    guard frames > 0, let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: frames) else { return nil }
    buffer.frameLength = frames
    let status = CMSampleBufferCopyPCMDataIntoAudioBufferList(sample, at: 0, frameCount: Int32(frames), into: buffer.mutableAudioBufferList)
    return status == noErr ? buffer : nil
}

@available(macOS 13.0, *)
final class SystemAudio: NSObject, SCStreamOutput, SCStreamDelegate {
    private var stream: SCStream?
    private let resampler = Resampler()
    private let queue = DispatchQueue(label: "jarvis.audio")

    func start() {
        SCShareableContent.getExcludingDesktopWindows(false, onScreenWindowsOnly: true) { content, error in
            guard let display = content?.displays.first else {
                fail("permission-screen", error?.localizedDescription ?? "")
            }
            let filter = SCContentFilter(display: display, excludingApplications: [], exceptingWindows: [])
            let config = SCStreamConfiguration()
            config.capturesAudio = true
            config.sampleRate = 48000
            config.channelCount = 1
            // The video can't be turned off: keep it tiny and slow.
            config.width = 2
            config.height = 2
            config.minimumFrameInterval = CMTime(value: 1, timescale: 1)
            let stream = SCStream(filter: filter, configuration: config, delegate: self)
            do {
                try stream.addStreamOutput(self, type: .audio, sampleHandlerQueue: self.queue)
                try stream.addStreamOutput(self, type: .screen, sampleHandlerQueue: self.queue)
            } catch {
                fail("system-audio", error.localizedDescription)
            }
            stream.startCapture { error in
                if let error = error { fail("system-audio", error.localizedDescription) }
            }
            self.stream = stream
        }
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .audio, sample.isValid, let buffer = pcmBuffer(sample) else { return }
        resampler.push(buffer)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        fail("system-audio", error.localizedDescription)
    }
}

var systemAudio: AnyObject?

func recordSystem() {
    guard #available(macOS 13.0, *) else { fail("unsupported-system") }
    // The first time, macOS shows its own dialog; the permission applies to the next recording.
    if !CGPreflightScreenCaptureAccess() {
        _ = CGRequestScreenCaptureAccess()
        fail("permission-screen")
    }
    let capture = SystemAudio()
    systemAudio = capture
    capture.start()
}

final class LiveSpeech: NSObject {
    private let audio = AVAudioEngine()
    private let queue = DispatchQueue(label: "jarvis.live-speech")
    private let lock = NSLock()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var tasks: [SFSpeechRecognitionTask] = []
    private var silence: DispatchWorkItem?
    private var hasSpeech = false
    private var ended = false
    private var stopInput = ""

    func start(locale: String) {
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: locale)), recognizer.isAvailable else { fail("speech-unavailable") }
        SFSpeechRecognizer.requestAuthorization { status in
            guard status == .authorized else { fail(status == .denied ? "speech-permission" : "speech-unavailable") }
            AVCaptureDevice.requestAccess(for: .audio) { allowed in
                guard allowed else { fail("permission-microphone") }
                DispatchQueue.main.async { self.begin(recognizer) }
            }
        }
    }

    private func begin(_ recognizer: SFSpeechRecognizer) {
        self.recognizer = recognizer
        let input = audio.inputNode
        let format = input.outputFormat(forBus: 0)
        guard format.channelCount > 0 else { fail("microphone-unavailable") }
        newRequest()
        input.installTap(onBus: 0, bufferSize: 1024, format: format) { [weak self] buffer, _ in
            guard let self = self else { return }
            self.queue.async { self.receive(buffer) }
        }
        do { audio.prepare(); try audio.start() } catch { fail("microphone-unavailable", error.localizedDescription) }
        FileHandle.standardInput.readabilityHandler = { handle in
            let data = handle.availableData
            if !data.isEmpty {
                self.stopInput += String(data: data, encoding: .utf8) ?? ""
                if self.stopInput.contains("stop") { self.end() }
                return
            }
            FileHandle.standardInput.readabilityHandler = nil
            self.end()
        }
    }

    private func newRequest() {
        let next = SFSpeechAudioBufferRecognitionRequest()
        next.shouldReportPartialResults = true
        next.taskHint = .dictation
        request = next
        guard let recognizer = recognizer else { return }
        let task = recognizer.recognitionTask(with: next) { [weak self] result, error in
            guard let self = self else { return }
            if let result = result {
                self.write(["type": result.isFinal ? "final" : "interim", "text": result.bestTranscription.formattedString])
                if result.isFinal && self.ended { self.finish() }
            }
            if error != nil {
                if self.ended { self.finish() }
                else { self.write(["type": "error", "code": "speech-unavailable"]); exit(1) }
            }
        }
        tasks.append(task)
    }

    private func receive(_ buffer: AVAudioPCMBuffer) {
        guard !ended else { return }
        request?.append(buffer)
        guard let samples = buffer.floatChannelData?[0], buffer.frameLength > 0 else { return }
        var energy = 0.0
        for i in 0..<Int(buffer.frameLength) { energy += Double(samples[i] * samples[i]) }
        let voiced = sqrt(energy / Double(buffer.frameLength)) > 0.012
        if voiced {
            hasSpeech = true
            silence?.cancel()
            silence = nil
        } else if hasSpeech && silence == nil {
            let work = DispatchWorkItem { [weak self] in self?.finishPhrase() }
            silence = work
            queue.asyncAfter(deadline: .now() + 0.8, execute: work)
        }
    }

    private func finishPhrase() {
        guard !ended, hasSpeech else { return }
        hasSpeech = false
        silence = nil
        request?.endAudio()
        newRequest()
    }

    private func end() {
        queue.async {
            guard !self.ended else { return }
            self.ended = true
            self.silence?.cancel()
            self.silence = nil
            FileHandle.standardInput.readabilityHandler = nil
            self.audio.stop()
            self.audio.inputNode.removeTap(onBus: 0)
            self.request?.endAudio()
            DispatchQueue.global().asyncAfter(deadline: .now() + 3) { self.finish() }
        }
    }

    private func finish() {
        queue.async {
            guard self.ended else { return }
            self.write(["type": "stopped"])
            exit(0)
        }
    }

    private func write(_ value: [String: Any]) {
        guard let data = try? JSONSerialization.data(withJSONObject: value), let line = String(data: data, encoding: .utf8) else { return }
        lock.lock(); defer { lock.unlock() }
        try? FileHandle.standardOutput.write(contentsOf: Data((line + "\n").utf8))
    }
}

var liveSpeech: LiveSpeech?

func startSpeech(_ locale: String) {
    let speech = LiveSpeech()
    liveSpeech = speech
    speech.start(locale: locale)
}

// MARK: main

signal(SIGPIPE, SIG_IGN)
switch CommandLine.arguments.dropFirst().first ?? "" {
case "mic": recordMic()
case "system": recordSystem()
case "speech": startSpeech(CommandLine.arguments.dropFirst(2).first ?? "fr-FR")
default: fail("usage", "jarvis-audio mic | system | speech [locale]")
}
dispatchMain()
