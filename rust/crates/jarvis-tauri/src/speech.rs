// The speech recognition of Windows (#569), for the dictation, the Dialogue and the Assistant: nothing leaves
// the computer. The server asks with speech-start and speech-stop; each phrase goes back to native_speech.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use jarvis_core::native_speech;
use serde_json::Value;
use windows::core::{w, Interface, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Globalization::{LCIDToLocaleName, LocaleNameToLCID};
use windows::Win32::Media::Speech::*;
use windows::Win32::System::Com::*;

/// The session in progress: a newer one, or 0, ends the thread of the one before.
static SESSION: AtomicU64 = AtomicU64::new(0);

pub fn command(cmd: &str, msg: &Value) {
    let text = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    if cmd == "speech-stop" {
        SESSION.store(0, Ordering::SeqCst);
        return;
    }
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let mine = NEXT.fetch_add(1, Ordering::SeqCst);
    SESSION.store(mine, Ordering::SeqCst);
    let (id, language) = (text("id"), text("language"));
    std::thread::spawn(move || {
        let (kind, code) = match unsafe { listen(&id, &language, mine) } {
            Ok(true) => ("stopped", ""),
            Ok(false) => ("error", "languageUnavailable"),
            Err(e) if e.code() == E_ACCESSDENIED => ("error", "microphonePermission"),
            Err(_) => ("error", "nativeSpeechUnavailable"),
        };
        native_speech::event(&id, kind, "", code);
    });
}

/// Windows has at least one speech recognizer.
pub fn available() -> bool {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        recognizers().is_ok_and(|l| !l.is_empty())
    }
}

/// The languages of the recognizers ("fr-FR"), for Settings > AI to say when Jarvis's is missing (#625).
pub fn languages() -> Option<Vec<String>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let list = recognizers().ok()?;
        let mut out = Vec::new();
        for lcid in list.into_iter().flat_map(|(_, l)| l) {
            let mut buf = [0u16; 85];
            let n = LCIDToLocaleName(lcid, Some(&mut buf), 0);
            if n > 1 {
                out.push(String::from_utf16_lossy(&buf[..n as usize - 1]));
            }
        }
        Some(out)
    }
}

/// The recognizers with their languages, as LCIDs.
unsafe fn recognizers() -> Result<Vec<(ISpObjectToken, Vec<u32>)>> {
    let category: ISpObjectTokenCategory =
        CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_ALL)?;
    category.SetId(SPCAT_RECOGNIZERS, false)?;
    let tokens = category.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
    let mut count = 0;
    tokens.GetCount(&mut count)?;
    let mut out = Vec::new();
    for i in 0..count {
        let token = tokens.Item(i)?;
        // "40C", or "409;9"
        let said = token
            .OpenKey(w!("Attributes"))
            .and_then(|k| k.GetStringValue(w!("Language")))
            .map(|s| taken(s))
            .unwrap_or_default();
        let languages = said
            .split(';')
            .filter_map(|x| u32::from_str_radix(x.trim(), 16).ok())
            .collect();
        out.push((token, languages));
    }
    Ok(out)
}

/// The text of a string Windows allocated, which is freed.
unsafe fn taken(s: PWSTR) -> String {
    if s.is_null() {
        return String::new();
    }
    let text = s.to_string().unwrap_or_default();
    CoTaskMemFree(Some(s.0 as _));
    text
}

/// The very language, or the same one of another country.
fn best(wanted: u32, installed: &[Vec<u32>]) -> Option<usize> {
    let has = |f: &dyn Fn(u32) -> bool| installed.iter().position(|l| l.iter().any(|x| f(*x)));
    has(&|x| x == wanted).or_else(|| has(&|x| x & 0x3FF == wanted & 0x3FF))
}

/// Listens until the session changes. Ok(false): no recognizer for this language.
unsafe fn listen(id: &str, language: &str, mine: u64) -> Result<bool> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let wanted = LocaleNameToLCID(&HSTRING::from(language), 0);
    let list = recognizers()?;
    let languages: Vec<Vec<u32>> = list.iter().map(|(_, l)| l.clone()).collect();
    let Some(i) = best(wanted, &languages).filter(|_| wanted != 0) else {
        return Ok(false);
    };
    let engine: ISpRecognizer = CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_ALL)?;
    engine.SetRecognizer(&list[i].0)?;
    // the microphone chosen in Windows
    let mic: windows::core::IUnknown = CoCreateInstance(&SpMMAudioIn, None, CLSCTX_ALL)?;
    engine.SetInput(&mic, true)?;
    let context = engine.CreateRecoContext()?;
    context.SetNotifyWin32Event()?;
    let interest = [SPEI_HYPOTHESIS, SPEI_RECOGNITION, SPEI_END_SR_STREAM]
        .iter()
        .fold((1u64 << 30) | (1u64 << 33), |all, e| all | 1u64 << e.0);
    context.SetInterest(interest, interest)?;
    let grammar = context.CreateGrammar(0)?;
    grammar.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
    grammar.SetDictationState(SPRS_ACTIVE)?;

    let mut interim_at = Instant::now();
    let mut stopping: Option<Instant> = None;
    loop {
        if stopping.is_none() && SESSION.load(Ordering::SeqCst) != mine {
            // what was already said is still recognized
            stopping = Some(Instant::now());
            engine.SetRecoState(SPRST_INACTIVE)?;
        }
        if stopping.is_some_and(|t| t.elapsed() > Duration::from_secs(4)) {
            return Ok(true);
        }
        let _ = context.WaitForNotifyEvent(100);
        loop {
            let (mut e, mut got) = (SPEVENT::default(), 0);
            context.GetEvents(1, &mut e, &mut got)?;
            if got == 0 {
                break;
            }
            let kind = SPEVENTENUM(e._bitfield & 0xFFFF);
            // the event owns the object it carries
            let result = ((e._bitfield >> 16) == SPET_LPARAM_IS_OBJECT.0 && e.lParam.0 != 0)
                .then(|| windows::core::IUnknown::from_raw(e.lParam.0 as *mut _));
            if kind == SPEI_END_SR_STREAM {
                return Ok(true);
            }
            let interim = kind == SPEI_HYPOTHESIS;
            if interim && interim_at.elapsed() < Duration::from_millis(180) {
                continue;
            }
            let Some(result) = result.and_then(|r| r.cast::<ISpRecoResult>().ok()) else {
                continue;
            };
            let mut said = PWSTR::null();
            // from the first to the last word
            if result
                .GetText(u32::MAX, u32::MAX, true, &mut said, None)
                .is_err()
            {
                continue;
            }
            let said = taken(said);
            if said.trim().is_empty() {
                continue;
            }
            if interim {
                interim_at = Instant::now();
            }
            native_speech::event(id, if interim { "interim" } else { "final" }, &said, "");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_language_then_its_family() {
        let (fr, ca, us) = (0x40C, 0xC0C, 0x409);
        assert_eq!(best(fr, &[vec![us, 9], vec![ca], vec![fr]]), Some(2));
        assert_eq!(best(fr, &[vec![us, 9], vec![ca]]), Some(1));
        assert_eq!(best(fr, &[vec![us, 9]]), None);
    }

    /// The whole chain with the PC's own recognizer: `cargo test -- --ignored`, on a PC with a microphone.
    #[test]
    #[ignore]
    fn listens_with_the_real_engine() {
        assert!(available());
        SESSION.store(9, Ordering::SeqCst);
        let t = std::thread::spawn(|| unsafe { listen("x", "fr-FR", 9) });
        std::thread::sleep(Duration::from_secs(2));
        assert!(!t.is_finished(), "{:?}", t.join());
        SESSION.store(0, Ordering::SeqCst);
        assert!(t.join().unwrap().unwrap());
    }
}
