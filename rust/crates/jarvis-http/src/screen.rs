// Seeing the screen: the desktop host captures the window, the server waits for its picture.
// The Assistant's shortcut captures before the question is asked: that shot is kept until it is used.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::oneshot;

use jarvis_core::{assistant, recorder};

const WAIT: Duration = Duration::from_secs(8);
const SHOT_AGE: Duration = Duration::from_secs(120);

static WAITS: LazyLock<Mutex<HashMap<String, oneshot::Sender<Value>>>> =
    LazyLock::new(Mutex::default);
static SHOT: Mutex<Option<(Value, Instant)>> = Mutex::new(None);

/// The host's answer: for a waiting question, or the one the shortcut took ("assistant").
pub fn result(b: Value) {
    let id = b.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
    let shot = assistant::shot_from(&b);
    if id == "assistant" {
        *SHOT.lock().unwrap() = Some((shot, Instant::now()));
    } else if let Some(tx) = WAITS.lock().unwrap().remove(&id) {
        let _ = tx.send(shot);
    }
}

pub fn drop_shot() {
    *SHOT.lock().unwrap() = None;
}

/// The picture to send: the shortcut's when the question comes from it, else a new capture.
pub async fn take(from_shortcut: bool) -> Value {
    if from_shortcut {
        let kept = SHOT.lock().unwrap().take();
        if let Some((shot, at)) = kept {
            if at.elapsed() < SHOT_AGE {
                return shot;
            }
        }
    }
    let id = next_id().to_string();
    let (tx, rx) = oneshot::channel();
    WAITS.lock().unwrap().insert(id.clone(), tx);
    recorder::send_recorder(&json!({ "cmd": "screen", "id": id }));
    match tokio::time::timeout(WAIT, rx).await {
        Ok(Ok(shot)) => shot,
        _ => {
            WAITS.lock().unwrap().remove(&id);
            json!({ "error": "Je n'arrive pas à voir ton écran : Jarvis.exe (l'icône près de l'horloge) doit être lancé. Relance Jarvis depuis le menu Démarrer." })
        }
    }
}

/// Unique in this process, which is all a waiting capture needs.
fn next_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_shortcut_shot_is_used_once() {
        result(json!({ "id": "assistant", "image": "A".repeat(120), "title": "Notes" }));
        assert_eq!(take(true).await["title"], "Notes");
        assert!(SHOT.lock().unwrap().is_none());
    }
}
