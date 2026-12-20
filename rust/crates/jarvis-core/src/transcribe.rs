// The transcription of a meeting's chunks (#363). Not ported yet: the chunks are stored and kept
// waiting, so the health list stays empty and no audio is sent to a service. This module holds the
// shape the rest of the server expects, so the routes answer like Node does.

use serde_json::{json, Value};

/// The chunks still waiting, per meeting (transcribe.js `healthList`). Nothing fails yet, so it is empty.
pub fn health() -> Value {
    json!([])
}

/// The live text of a recording (transcribe.js `liveView`). The stream is not ported.
pub fn live_view(_id: &str) -> Value {
    Value::Null
}

/// A chunk is ready to be transcribed (transcribe.js `enqueue`). Nothing is done with it yet.
pub fn enqueue(_id: &str, _entry: &Value) {}

/// The recording ended (transcribe.js `onRecordingEnded`).
pub fn on_recording_ended(_id: &str) {}

/// "Réessayer": queue every chunk that still has audio and no text. Returns how many were queued.
pub fn retry(_id: &str) -> usize {
    0
}
