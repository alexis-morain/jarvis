// What Nemos sees of a window, on every system: its picture and its text, never those of a sensitive one.
// win.rs, mac.rs or linux.rs finds the window and reads it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::RgbImage;
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::ui;
use crate::win::{self, Win};

pub const TEXT_MAX: usize = 40_000;

// only the Windows capture (win.rs) needs it
#[cfg(any(windows, test))]
pub fn looks_blank(b: &RgbImage) -> bool {
    (1..8).all(|x| {
        (1..8).all(|y| {
            let p = b.get_pixel(b.width() * x / 8, b.height() * y / 8);
            p.0.iter().all(|c| *c < 6)
        })
    })
}

pub fn encode(b: &RgbImage, max_side: u32, quality: u8) -> String {
    let k = (max_side as f64 / b.width().max(b.height()) as f64).min(1.0);
    let size = |n: u32| ((n as f64 * k) as u32).max(1);
    let filter = image::imageops::FilterType::Triangle;
    let small = image::imageops::resize(b, size(b.width()), size(b.height()), filter);
    let mut out = Vec::new();
    // writing to memory cannot fail
    let _ = JpegEncoder::new_with_quality(&mut out, quality).encode_image(&small);
    base64::engine::general_purpose::STANDARD.encode(out)
}

/// The window of a question about the screen (`/api/screen/result`).
pub fn screenshot(app: &AppHandle, id: &str, target: Option<Win>) -> Value {
    let fail = |fr: &str, en: &str| json!({ "id": id, "error": ui::l(app, fr, en) });
    let Some(h) = target.filter(|h| win::exists(*h)) else {
        return fail(
            "Je ne sais pas encore quelle fenêtre regarder : clique sur la fenêtre à me montrer, puis redemande-moi.",
            "I don't know which window to look at yet: click the window to show me, then ask again.",
        );
    };
    if win::hidden(h) {
        return fail(
            "Cette fenêtre est réduite : affiche-la, puis redemande-moi.",
            "This window is minimised: bring it back, then ask again.",
        );
    }
    if let Some(e) = blocked(app, h) {
        return json!({ "id": id, "error": e });
    }
    match win::capture(h) {
        Some(b) => {
            json!({ "id": id, "image": encode(&b, 1600, 80), "title": win::title(h), "app": win::process(h) })
        }
        None => {
            // macOS asks once, then every capture fails without a word: say what is missing
            #[cfg(target_os = "macos")]
            if !win::capture_allowed() {
                return fail(
                    "Capture impossible : autorise l'enregistrement de l'écran pour Nemos dans Réglages Système > Confidentialité et sécurité.",
                    "Capture impossible: allow Screen Recording for Nemos in System Settings > Privacy & Security.",
                );
            }
            fail("La capture d'écran a échoué.", "The screenshot failed.")
        }
    }
}

/// Programs and titles Nemos never reads.
const BLOCKED_PROCESSES: [&str; 49] = [
    "keepass",
    "keepassxc",
    "1password",
    "bitwarden",
    "lastpass",
    "dashlane",
    "enpass",
    "nordpass",
    "roboform",
    "keeper",
    "consent",
    "credentialuibroker",
    "logonui",
    "lockapp",
    "securityhealthsystray",
    "secpol",
    "mmc",
    "regedit",
    "taskmgr",
    "cmd",
    "powershell",
    "pwsh",
    "windowsterminal",
    "wt",
    // macOS
    "keychain access",
    "passwords",
    "securityagent",
    "system settings",
    "system preferences",
    "activity monitor",
    "terminal",
    "iterm",
    "keeper password manager",
    // Linux
    "seahorse",
    "gcr-prompter",
    "pinentry",
    "polkit-gnome-authentication-agent-1",
    "polkit-kde-authentication-agent-1",
    "kwalletmanager5",
    "kwalletmanager",
    "gnome-terminal-server",
    "gnome-terminal",
    "konsole",
    "xterm",
    "lxterminal",
    "xfce4-terminal",
    "kitty",
    "alacritty",
    "foot",
];
const BLOCKED_TITLES: [&str; 13] = [
    "mot de passe",
    "password",
    "contrôle de compte",
    "user account control",
    "banque",
    "bank",
    "paypal",
    "carte bancaire",
    "credit card",
    "sécurité windows",
    "windows security",
    "gestionnaire d'identification",
    "credential manager",
];

pub fn blocked(app: &AppHandle, h: Win) -> Option<String> {
    if win::names(h)
        .iter()
        .any(|n| BLOCKED_PROCESSES.contains(&n.as_str()))
    {
        return Some(ui::l(
            app,
            "Refusé : Nemos ne lit ni n'écrit dans cette fenêtre (application sensible).",
            "Refused: Nemos never reads or types in this window (sensitive app).",
        ));
    }
    let t = win::title(h).to_lowercase();
    BLOCKED_TITLES.iter().any(|b| t.contains(b)).then(|| {
        ui::l(
            app,
            "Refusé : cette fenêtre semble sensible (mot de passe, banque, sécurité).",
            "Refused: this window looks sensitive (password, bank, security).",
        )
    })
}

// ---- the Assistant (#251): the window's picture and its whole text ----

static GRABBING: AtomicBool = AtomicBool::new(false);

/// Reading the text of some windows never ends: the picture then goes without it.
const TEXT_WAIT: Duration = Duration::from_secs(5);

/// Lets the next capture start, even when this one panicked (#726).
struct Grabbing;

impl Drop for Grabbing {
    fn drop(&mut self) {
        GRABBING.store(false, Ordering::SeqCst);
    }
}

pub fn grab_for_assistant(app: &AppHandle) {
    grab(app, ui::open_assistant);
}

/// A question asked to the small sphere: the window in front goes with it, and nothing opens.
pub fn grab_for_voice(app: &AppHandle) {
    grab(app, |app| ui::tell_voice(app, "seen"));
}

fn grab(app: &AppHandle, then: fn(&AppHandle)) {
    if GRABBING.swap(true, Ordering::SeqCst) {
        return;
    }
    // now: opening the chat changes the window in front. A window of Windows cannot cross threads, its number can.
    let target = win::target().map(win::id);
    let app = app.clone();
    std::thread::spawn(move || {
        let grabbing = Grabbing;
        let start = Instant::now();
        let shot = read_window(&app, target.map(win::from_id));
        let failed = shot.get("error").is_some();
        crate::hotkeys::post(&app, "/api/assistant/context", &shot);
        ui::log(
            &app,
            &format!(
                "Assistant : capture en {} ms{}",
                start.elapsed().as_millis(),
                if failed { " (échec)" } else { "" }
            ),
        );
        drop(grabbing);
        then(&app);
    });
}

/// The text selected in the app in front (#739), read when its shortcut is pressed and at no other time.
/// The Assistant shows it, and nothing leaves the computer until the user asks something.
pub fn grab_selection(app: &AppHandle) {
    if GRABBING.swap(true, Ordering::SeqCst) {
        return;
    }
    // never the last window used: only what the user has in front of them
    let target = win::app_window(win::foreground()).map(win::id);
    let app = app.clone();
    std::thread::spawn(move || {
        let grabbing = Grabbing;
        let (tx, rx) = std::sync::mpsc::channel();
        let reader = app.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read_selection(&reader, target.map(win::from_id)));
        });
        let read = rx.recv_timeout(TEXT_WAIT).unwrap_or_else(|_| {
            json!({ "error": ui::l(&app,
                "Cette application met trop de temps à donner le texte sélectionné.",
                "This app takes too long to give the selected text.") })
        });
        let failed = read.get("error").is_some();
        crate::hotkeys::post(&app, "/api/assistant/context", &read);
        ui::log(
            &app,
            if failed {
                "Assistant : texte sélectionné non lu"
            } else {
                "Assistant : texte sélectionné lu"
            },
        );
        drop(grabbing);
        ui::open_assistant(&app);
    });
}

fn read_selection(app: &AppHandle, target: Option<Win>) -> Value {
    let fail = |fr: &str, en: &str| json!({ "error": ui::l(app, fr, en) });
    let Some(h) = target.filter(|h| win::exists(*h)) else {
        return fail(
            "Sélectionne d'abord du texte dans une autre application, puis refais le raccourci.",
            "Select some text in another app first, then press the shortcut again.",
        );
    };
    if let Some(e) = blocked(app, h) {
        return json!({ "error": e });
    }
    if let Err((fr, en)) = win::prepare(false) {
        return fail(fr, en);
    }
    let ui = match win::Ui::new() {
        Ok(ui) => ui,
        Err(e) => return json!({ "error": e }),
    };
    let mut password = false;
    // a browser only describes its page once asked: the first answers may be empty
    for wait in [0, 250, 500] {
        std::thread::sleep(Duration::from_millis(wait));
        if win::foreground() != h {
            break;
        }
        password = ui.password_focused();
        if password {
            continue;
        }
        let Some(text) = ui.selection() else { continue };
        // the user went elsewhere meanwhile: this may be the text of another window
        if win::foreground() != h {
            break;
        }
        return json!({
            "selection": true, "hwnd": win::id(h).to_string(), "title": win::title(h), "app": win::process(h),
            "text": text.chars().take(TEXT_MAX).collect::<String>(),
            "truncated": text.chars().count() > TEXT_MAX,
        });
    }
    if password {
        return fail(
            "Refusé : c'est un champ de mot de passe, ou cette application ne dit pas dans quel champ tu es.",
            "Refused: this is a password field, or this app doesn't say which field you are in.",
        );
    }
    fail(
        "Aucun texte sélectionné, ou cette application ne le laisse pas lire. Tu peux le coller ici, ou faire Ctrl + clic sur la petite sphère pour montrer toute la fenêtre.",
        "No text is selected, or this app doesn't let it be read. You can paste it here, or Ctrl + click the small sphere to show the whole window.",
    )
}

fn read_window(app: &AppHandle, target: Option<Win>) -> Value {
    let fail = |fr: &str, en: &str| json!({ "error": ui::l(app, fr, en) });
    let Some(h) = target.filter(|h| win::exists(*h)) else {
        return fail(
            "Je ne sais pas encore quelle fenêtre regarder : clique dans la fenêtre à me montrer, puis refais Ctrl + clic sur la sphère.",
            "I don't know which window to look at yet: click in the window to show me, then Ctrl + click the sphere again.",
        );
    };
    if let Some(e) = blocked(app, h) {
        return json!({ "error": e });
    }
    if win::hidden(h) {
        return fail(
            "Cette fenêtre est réduite : affiche-la, puis refais Ctrl + clic sur la sphère.",
            "This window is minimised: bring it back, then Ctrl + click the sphere again.",
        );
    }
    let mut d = json!({
        "hwnd": win::id(h).to_string(), "title": win::title(h), "app": win::process(h),
        "text": "", "source": "", "truncated": false,
    });
    if let Some(b) = win::capture(h) {
        d["image"] = json!(encode(&b, 1600, 80));
    }
    // on a thread of its own, which finishes alone when it is too slow
    let (tx, rx) = std::sync::mpsc::channel();
    let (reader, id, mut read) = (app.clone(), win::id(h), d.clone());
    std::thread::spawn(move || {
        let done = win::read_into(&reader, win::from_id(id), &mut read);
        let _ = tx.send((read, done.err()));
    });
    let failed = match rx.recv_timeout(TEXT_WAIT) {
        Ok((read, e)) => {
            d = read;
            e
        }
        Err(_) => Some("trop long".to_owned()),
    };
    if let Some(e) = failed {
        ui::log(
            app,
            &format!("Assistant : lecture du texte impossible ({e})"),
        );
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_black_capture_is_blank() {
        let mut b = RgbImage::new(80, 80);
        assert!(looks_blank(&b));
        b.put_pixel(40, 40, image::Rgb([200, 200, 200]));
        assert!(!looks_blank(&b));
    }
}
