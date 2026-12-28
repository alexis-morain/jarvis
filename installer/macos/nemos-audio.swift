// nemos-audio: records one audio track for Nemos on macOS and writes it to stdout as 16 kHz mono 16-bit PCM.
//   nemos-audio mic      the default microphone
//   nemos-audio system   the sound the computer plays (ScreenCaptureKit, macOS 13 or later)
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
    // Nemos has stopped listening: nothing left to do.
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

var engine = AVAudioEngine()
let micResampler = Resampler()
var micStarts = 0

/// The microphone's channels averaged into one. While an app uses voice processing (a call, or a web page
/// asking for echo cancellation) a MacBook shows its three microphones as three channels, which
/// AVAudioConverter turns into silence when asked for one. One or two channels are left to the converter.
func mono(_ buffer: AVAudioPCMBuffer) -> AVAudioPCMBuffer {
    let channels = Int(buffer.format.channelCount)
    guard channels > 2, !buffer.format.isInterleaved, let source = buffer.floatChannelData,
          let format = AVAudioFormat(commonFormat: .pcmFormatFloat32, sampleRate: buffer.format.sampleRate, channels: 1, interleaved: false),
          let mixed = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: buffer.frameLength),
          let target = mixed.floatChannelData else { return buffer }
    for i in 0..<Int(buffer.frameLength) {
        var sum: Float = 0
        for c in 0..<channels { sum += source[c][i] }
        target[0][i] = sum / Float(channels)
    }
    mixed.frameLength = buffer.frameLength
    return mixed
}

/// When the last block came, and whether the microphone was restarted since.
var micLast: UInt64 = 0
var micRestarted = false

/// One block of the microphone. The time lost to a restart is written as silence first, so the track
/// stays in step with the computer's sound.
func micBlock(_ buffer: AVAudioPCMBuffer) {
    let now = DispatchTime.now().uptimeNanoseconds
    if micRestarted, micLast > 0 {
        micRestarted = false
        let lost = Double(now - micLast) / 1e9 - Double(buffer.frameLength) / buffer.format.sampleRate
        let frames = AVAudioFrameCount(max(0, min(lost, 10)) * rate)
        if frames > 0, let silence = AVAudioPCMBuffer(pcmFormat: outFormat, frameCapacity: frames),
           let samples = silence.int16ChannelData {
            memset(samples[0], 0, Int(frames) * 2)
            silence.frameLength = frames
            emit(silence)
        }
    }
    micLast = now
    micResampler.push(mono(buffer))
}

/// Starts the microphone, again after each change of its shape: macOS stops the engine whenever the input
/// changes (voice processing turned on or off by any app, a headset plugged in) and leaves it stopped.
/// `retries`: the new input may take a moment to settle; the first start has none and fails at once.
func startMic(retries: Int = 0) {
    micStarts += 1
    let turn = micStarts
    if turn > 1 {
        // a stopped engine keeps the shape of the old input: a new one reads the current shape
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        engine = AVAudioEngine()
        micRestarted = true
    }
    let input = engine.inputNode
    let format = input.outputFormat(forBus: 0)
    var problem: (code: String, detail: String)?
    if format.sampleRate == 0 || format.channelCount == 0 {
        problem = ("no-microphone", "")
    } else {
        input.installTap(onBus: 0, bufferSize: 4096, format: format) { buffer, _ in micBlock(buffer) }
        do { try engine.start() } catch { problem = ("microphone", error.localizedDescription) }
    }
    guard let problem = problem else { return }
    if retries == 0 { fail(problem.code, problem.detail) }
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
        // a newer change has already restarted it
        if turn == micStarts { startMic(retries: retries - 1) }
    }
}

func watchMic() {
    NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: nil, queue: nil) { note in
        // macOS tells it from a queue of its own, where taking the engine down can block for good:
        // it is done from the main queue, a moment later
        DispatchQueue.main.async {
            // an engine already replaced may still report
            if (note.object as AnyObject?) === engine { startMic(retries: 10) }
        }
    }
}

func recordMic() {
    switch AVCaptureDevice.authorizationStatus(for: .audio) {
    case .authorized:
        watchMic()
        startMic()
    case .notDetermined:
        AVCaptureDevice.requestAccess(for: .audio) { granted in
            if !granted { fail("permission-microphone") }
            DispatchQueue.main.async {
                watchMic()
                startMic()
            }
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
    private let queue = DispatchQueue(label: "nemos.audio")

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

// Core Audio process tap (macOS 14.2+): only the "System audio recording" permission, no screen
// recording, no purple indicator, no monthly "continue to allow?" prompt that ScreenCaptureKit brings.
@available(macOS 14.2, *)
final class ProcessTap {
    private var tapID = AudioObjectID(kAudioObjectUnknown)
    private var aggregateID = AudioObjectID(kAudioObjectUnknown)
    private var procID: AudioDeviceIOProcID?
    private let resampler = Resampler()
    private let queue = DispatchQueue(label: "nemos.tap")
    private var outputListener: AudioObjectPropertyListenerBlock?

    func start() {
        build()
        // Headphones plugged in mid-meeting: the aggregate follows the old device, so rebuild it.
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultOutputDevice,
                                                 mScope: kAudioObjectPropertyScopeGlobal,
                                                 mElement: kAudioObjectPropertyElementMain)
        let listener: AudioObjectPropertyListenerBlock = { [weak self] _, _ in
            self?.queue.async { self?.teardown(); self?.build() }
        }
        outputListener = listener
        AudioObjectAddPropertyListenerBlock(AudioObjectID(kAudioObjectSystemObject), &address, queue, listener)
    }

    private func build() {
        // Leave out Nemos's own voice: the meeting is what the others say.
        let own = ownProcessObjects()
        let description = CATapDescription(stereoGlobalTapButExcludeProcesses: own)
        description.uuid = UUID()
        description.muteBehavior = .unmuted
        description.isPrivate = true
        description.name = "Nemos"
        var status = AudioHardwareCreateProcessTap(description, &tapID)
        guard status == noErr else { fail("system-audio", "tap \(status)") }

        guard let outputUID = defaultOutputUID() else { fail("system-audio", "no output device") }
        let aggregate: [String: Any] = [
            kAudioAggregateDeviceNameKey: "Nemos tap",
            kAudioAggregateDeviceUIDKey: "fr.morain.nemos.tap." + UUID().uuidString,
            kAudioAggregateDeviceMainSubDeviceKey: outputUID,
            kAudioAggregateDeviceIsPrivateKey: true,
            kAudioAggregateDeviceIsStackedKey: false,
            kAudioAggregateDeviceTapAutoStartKey: true,
            kAudioAggregateDeviceSubDeviceListKey: [[kAudioSubDeviceUIDKey: outputUID]],
            kAudioAggregateDeviceTapListKey: [[kAudioSubTapDriftCompensationKey: true,
                                               kAudioSubTapUIDKey: description.uuid.uuidString]],
        ]
        status = AudioHardwareCreateAggregateDevice(aggregate as CFDictionary, &aggregateID)
        guard status == noErr else { fail("system-audio", "aggregate \(status)") }

        var asbd = AudioStreamBasicDescription()
        var size = UInt32(MemoryLayout<AudioStreamBasicDescription>.size)
        var address = AudioObjectPropertyAddress(mSelector: kAudioTapPropertyFormat,
                                                 mScope: kAudioObjectPropertyScopeGlobal,
                                                 mElement: kAudioObjectPropertyElementMain)
        status = AudioObjectGetPropertyData(tapID, &address, 0, nil, &size, &asbd)
        guard status == noErr, let format = AVAudioFormat(streamDescription: &asbd) else {
            fail("system-audio", "format \(status)")
        }
        status = AudioDeviceCreateIOProcIDWithBlock(&procID, aggregateID, queue) { [weak self] _, input, _, _, _ in
            guard let self = self,
                  let buffer = AVAudioPCMBuffer(pcmFormat: format, bufferListNoCopy: input, deallocator: nil) else { return }
            self.resampler.push(buffer)
        }
        guard status == noErr else { fail("system-audio", "ioproc \(status)") }
        status = AudioDeviceStart(aggregateID, procID)
        guard status == noErr else { fail("system-audio", "start \(status)") }
    }

    private func teardown() {
        if aggregateID != kAudioObjectUnknown {
            AudioDeviceStop(aggregateID, procID)
            if let procID = procID { AudioDeviceDestroyIOProcID(aggregateID, procID) }
            AudioHardwareDestroyAggregateDevice(aggregateID)
        }
        if tapID != kAudioObjectUnknown { AudioHardwareDestroyProcessTap(tapID) }
        procID = nil
        aggregateID = AudioObjectID(kAudioObjectUnknown)
        tapID = AudioObjectID(kAudioObjectUnknown)
    }

    private func defaultOutputUID() -> String? {
        var device = AudioObjectID(kAudioObjectUnknown)
        var size = UInt32(MemoryLayout<AudioObjectID>.size)
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultOutputDevice,
                                                 mScope: kAudioObjectPropertyScopeGlobal,
                                                 mElement: kAudioObjectPropertyElementMain)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device) == noErr else { return nil }
        var uid: Unmanaged<CFString>?
        size = UInt32(MemoryLayout<Unmanaged<CFString>?>.size)
        address.mSelector = kAudioDevicePropertyDeviceUID
        guard AudioObjectGetPropertyData(device, &address, 0, nil, &size, &uid) == noErr, let uid = uid else { return nil }
        return uid.takeRetainedValue() as String
    }

    // The helper and its parent (the Nemos app, which speaks through its web view).
    private func ownProcessObjects() -> [AudioObjectID] {
        [getpid(), getppid()].compactMap { pid -> AudioObjectID? in
            var pid = pid
            var object = AudioObjectID(kAudioObjectUnknown)
            var size = UInt32(MemoryLayout<AudioObjectID>.size)
            var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyTranslatePIDToProcessObject,
                                                     mScope: kAudioObjectPropertyScopeGlobal,
                                                     mElement: kAudioObjectPropertyElementMain)
            let status = AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address,
                                                    UInt32(MemoryLayout<pid_t>.size), &pid, &size, &object)
            return status == noErr && object != kAudioObjectUnknown ? object : nil
        }
    }
}

var systemAudio: AnyObject?

func recordSystem() {
    // NEMOS_AUDIO_SCK=1 forces the older ScreenCaptureKit path, to compare or work around a tap problem.
    if #available(macOS 14.2, *), ProcessInfo.processInfo.environment["NEMOS_AUDIO_SCK"] != "1" {
        let tap = ProcessTap()
        systemAudio = tap
        tap.start()
        return
    }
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
    private let queue = DispatchQueue(label: "nemos.live-speech")
    private let lock = NSLock()
    private var recognizer: SFSpeechRecognizer?
    private var request: SFSpeechAudioBufferRecognitionRequest?
    private var tasks: [SFSpeechRecognitionTask] = []
    private var silence: DispatchWorkItem?
    private var hasSpeech = false
    private var ended = false
    private var stopInput = ""
    private var onDevice = false

    /// `onDevice`: the voice must not leave this Mac. Refused rather than sent to Apple when the language is not here.
    func start(locale: String, onDevice: Bool) {
        guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: locale)), recognizer.isAvailable else { fail("speech-unavailable") }
        if onDevice && !recognizer.supportsOnDeviceRecognition { fail("speech-unavailable", "not on this Mac: \(locale)") }
        self.onDevice = onDevice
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
        next.requiresOnDeviceRecognition = onDevice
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

/// The languages recognized without Apple's servers, for the settings. Asks for no permission.
func listOnDeviceLanguages() {
    // macOS answers in under a second; never keep the caller waiting for long
    DispatchQueue.global().asyncAfter(deadline: .now() + 10) { fail("speech-unavailable", "no answer") }
    let here = SFSpeechRecognizer.supportedLocales().filter { SFSpeechRecognizer(locale: $0)?.supportsOnDeviceRecognition == true }
    let line = try! JSONSerialization.data(withJSONObject: ["onDevice": here.map { $0.identifier }.sorted()])
    FileHandle.standardOutput.write(line + Data([10]))
    exit(0)
}

func startSpeech(_ locale: String, onDevice: Bool) {
    let speech = LiveSpeech()
    liveSpeech = speech
    speech.start(locale: locale, onDevice: onDevice)
}

// MARK: main

signal(SIGPIPE, SIG_IGN)
// Nemos quit or crashed while macOS still waits on a permission prompt: nothing is written, so
// no broken pipe ends this helper. Leave when the parent is gone instead of lingering.
let parent = getppid()
let watchParent = DispatchSource.makeTimerSource(queue: .global())
watchParent.schedule(deadline: .now() + 2, repeating: 2)
watchParent.setEventHandler { if getppid() != parent { exit(0) } }
watchParent.resume()
switch CommandLine.arguments.dropFirst().first ?? "" {
case "mic": recordMic()
case "system": recordSystem()
case "speech": startSpeech(CommandLine.arguments.dropFirst(2).first ?? "fr-FR", onDevice: CommandLine.arguments.contains("--on-device"))
case "speech-languages": listOnDeviceLanguages()
default: fail("usage", "nemos-audio mic | system | speech [locale] [--on-device] | speech-languages")
}
dispatchMain()
