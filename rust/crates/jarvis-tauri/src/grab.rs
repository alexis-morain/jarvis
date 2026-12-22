// The keys, on macOS and Linux (X11): the system hands over the shortcuts Jarvis asked for, and nothing else.
// They need a key besides Ctrl, Alt, Shift and the Windows or Command one (jarvis-core's shortcuts.rs).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut as Global};

use crate::hotkeys::{mod_bit, Shortcut, ALT, CTRL, SHIFT, WIN, WIN_RIGHT};
use crate::{ui, win};

static KEYS: OnceLock<SyncSender<(u32, bool)>> = OnceLock::new();
/// What is asked of the system, with the keys of each: Ctrl and the like first.
static ASKED: Mutex<Vec<(Global, Vec<u32>)>> = Mutex::new(Vec::new());
static ON: AtomicBool = AtomicBool::new(false);

pub fn start(_app: &AppHandle, tx: SyncSender<(u32, bool)>) {
    let _ = KEYS.set(tx);
}

fn keys_of(s: &Shortcut) -> Option<(Global, Vec<u32>)> {
    let mut keys: Vec<u32> = s.keys.iter().copied().collect();
    keys.sort_by_key(|k| mod_bit(*k) == 0);
    let key = *keys.last().filter(|k| mod_bit(**k) == 0)?;
    let names: Vec<String> = keys
        .iter()
        .map(|k| match *k {
            CTRL => "Ctrl".into(),
            ALT => "Alt".into(),
            SHIFT => "Shift".into(),
            WIN => "Super".into(),
            0x20 => "Space".into(),
            0x70.. => format!("F{}", key - 0x6F),
            k => char::from(k as u8).into(),
        })
        .collect();
    Some((names.join("+").parse().ok()?, keys))
}

fn ask(app: &AppHandle, on: bool) {
    for (s, _) in ASKED.lock().unwrap().iter() {
        let done = if on {
            app.global_shortcut().register(*s)
        } else {
            app.global_shortcut().unregister(*s)
        };
        if let (true, Err(e)) = (on, done) {
            ui::log(app, &format!("Raccourci {s} indisponible : {e}"));
        }
    }
}

/// The shortcuts of the settings.
pub fn take(app: &AppHandle, all: Vec<Shortcut>) {
    let on = ON.load(Ordering::Relaxed);
    if on {
        ask(app, false);
    }
    let mut list: Vec<(Global, Vec<u32>)> = Vec::new();
    for one in all.iter().filter_map(keys_of) {
        // a hold and a double press share their keys
        if !list.iter().any(|(s, _)| *s == one.0) {
            list.push(one);
        }
    }
    *ASKED.lock().unwrap() = list;
    if on {
        ask(app, true);
    }
}

/// While a shortcut is being recorded in the settings, the keys go to the page.
pub fn pause(app: &AppHandle, on: bool) {
    let want = !on && win::sees_windows();
    if ON.swap(want, Ordering::Relaxed) != want {
        ask(app, want);
    }
}

/// From the plugin. False when it is not one of these shortcuts.
pub fn event(s: &Global, pressed: bool) -> bool {
    let asked = ASKED.lock().unwrap();
    let Some((_, keys)) = asked.iter().find(|(a, _)| a == s) else {
        return false;
    };
    let Some(tx) = KEYS.get() else { return true };
    if pressed {
        for k in keys {
            let _ = tx.try_send((*k, true));
        }
    } else if let Some(k) = keys.last() {
        // the others are looked at until they are released (`really_down`)
        let _ = tx.try_send((*k, false));
    }
    true
}

pub fn really_down(vk: u32) -> bool {
    win::pressed(vk) || (vk == WIN && win::pressed(WIN_RIGHT))
}

/// Waits for the user to touch the mouse or press Escape twice, for as long as `on`. Jarvis never moves the mouse.
pub fn wait_touch(_app: &AppHandle, on: impl Fn() -> bool) -> Option<&'static str> {
    let (x0, y0) = win::mouse();
    let (mut escape, mut was_down): (Option<Instant>, bool) = (None, false);
    while on() {
        std::thread::sleep(Duration::from_millis(30));
        let (x, y) = win::mouse();
        if (x - x0).abs() + (y - y0).abs() > 3 || win::clicking() {
            return Some("souris");
        }
        let down = win::pressed(0x1B);
        if down && !was_down {
            let now = Instant::now();
            if escape
                .replace(now)
                .is_some_and(|t| now - t < Duration::from_millis(600))
            {
                return Some("echap");
            }
        }
        was_down = down;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_shortcut_with_a_key_can_be_asked() {
        let of = |t| keys_of(&Shortcut::parse(t).unwrap());
        let (s, keys) = of("Ctrl+Shift+Space+Space").unwrap();
        assert_eq!(s, "Ctrl+Shift+Space".parse().unwrap());
        assert_eq!(keys.last(), Some(&0x20));
        assert_eq!(of("F9").unwrap().0, "F9".parse().unwrap());
        assert_eq!(of("Alt+Win+K").unwrap().0, "Alt+Super+K".parse().unwrap());
        assert!(of("Ctrl+Win").is_none());
    }
}
