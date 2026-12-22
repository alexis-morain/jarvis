// The keys, on Windows: a low-level hook sees every one and only queues it (hotkeys.rs decides what they mean).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Mutex, OnceLock};

use tauri::AppHandle;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::hotkeys::{mod_bit, paused, Shortcut, ALT, CTRL, SHIFT, WIN, WIN_RIGHT};
use crate::{ui, win};

static KEYS: OnceLock<SyncSender<(u32, bool)>> = OnceLock::new();
/// (key, modifiers) of the shortcuts with a letter, Space or an F key: kept from the app in front.
static SWALLOW: Mutex<Vec<(u32, u8)>> = Mutex::new(Vec::new());
static SWALLOWED: AtomicU32 = AtomicU32::new(0);

static TOUCHED: AtomicBool = AtomicBool::new(false);

/// Left and right keys are the same key.
fn norm(vk: u32) -> u32 {
    match vk {
        0xA2 | 0xA3 => CTRL,
        0xA0 | 0xA1 => SHIFT,
        0xA4 | 0xA5 => ALT,
        WIN_RIGHT => WIN,
        _ => vk,
    }
}

fn swallowed(s: &Shortcut) -> Option<(u32, u8)> {
    let key = s.keys.iter().find(|k| mod_bit(**k) == 0)?;
    Some((*key, s.keys.iter().map(|k| mod_bit(*k)).sum()))
}

unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != win::MARKER {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            if let Some(tx) = KEYS.get() {
                let _ = tx.try_send((norm(k.vkCode), down));
            }
            if swallow(k.vkCode, down) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// The letter, Space or F key of a shortcut must not also reach the app in front. Runs on every key: kept short.
fn swallow(vk: u32, down: bool) -> bool {
    let current = SWALLOWED.load(Ordering::Relaxed);
    if !down {
        if current == vk {
            SWALLOWED.store(0, Ordering::Relaxed);
        }
        return current == vk;
    }
    if current == vk {
        return true;
    }
    if mod_bit(norm(vk)) != 0 || paused() {
        return false;
    }
    // never wait here: Windows drops a slow hook
    let Ok(list) = SWALLOW.try_lock() else {
        return false;
    };
    if !list.iter().any(|(k, _)| *k == vk) {
        return false;
    }
    let bit = |vk: u32, bit: u8| if win::pressed(vk) { bit } else { 0 };
    let mods = bit(CTRL, 1) | bit(ALT, 2) | bit(SHIFT, 4) | bit(WIN, 8) | bit(WIN_RIGHT, 8);
    let hit = list.contains(&(vk, mods));
    if hit {
        SWALLOWED.store(vk, Ordering::Relaxed);
    }
    hit
}

pub fn start(app: &AppHandle, tx: SyncSender<(u32, bool)>) {
    let _ = KEYS.set(tx);
    let log = app.clone();
    std::thread::spawn(move || unsafe {
        let install = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        let mut current = install();
        if let Err(e) = &current {
            ui::log(&log, &format!("Raccourcis indisponibles : {e}"));
        }
        // Windows silently drops the hook (sleep, lock screen, slow PC): it is put back every minute
        SetTimer(None, 0, 60_000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER {
                if let Ok(fresh) = install() {
                    if let Ok(old) = std::mem::replace(&mut current, Ok(fresh)) {
                        let _ = UnhookWindowsHookEx(old);
                    }
                }
            }
        }
    });
}

/// The shortcuts of the settings.
pub fn take(_app: &AppHandle, all: Vec<Shortcut>) {
    *SWALLOW.lock().unwrap() = all.iter().filter_map(swallowed).collect();
}

/// The hook reads `paused` by itself.
pub fn pause(_app: &AppHandle, _on: bool) {}

pub fn really_down(vk: u32) -> bool {
    // Windows never saw a swallowed key go down
    vk == SWALLOWED.load(Ordering::Relaxed)
        || win::pressed(vk)
        || (vk == WIN && win::pressed(WIN_RIGHT))
}

unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Jarvis's own gestures are marked as injected by Windows
    if code >= 0 && unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) }.flags & LLMHF_INJECTED == 0 {
        TOUCHED.store(true, Ordering::SeqCst);
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Waits for the user to touch the mouse, for as long as `on`. Escape comes through the hook.
pub fn wait_touch(app: &AppHandle, on: impl Fn() -> bool) -> Option<&'static str> {
    TOUCHED.store(false, Ordering::SeqCst);
    let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) };
    if let Err(e) = &hook {
        ui::log(app, &format!("Mission (souris) : {e}"));
    }
    while on() && !TOUCHED.load(Ordering::SeqCst) {
        let mut msg = MSG::default();
        unsafe {
            MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {}
        }
    }
    if let Ok(h) = hook {
        let _ = unsafe { UnhookWindowsHookEx(h) };
    }
    TOUCHED.load(Ordering::SeqCst).then_some("souris")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_with_a_key_is_kept_from_the_app_in_front() {
        let s = |t| swallowed(&Shortcut::parse(t).unwrap());
        assert_eq!(s("Ctrl+Space"), Some((0x20, 1)));
        assert_eq!(s("Ctrl+Win"), None);
    }
}
