//! JavaScript bindings. IR values cross the boundary as plain JS objects whose
//! TypeScript types tsify generates from `ir.rs`.

use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use crate::ir::{ParseError, Pitch, Schedule, Score};

fn js_err(e: impl std::fmt::Display) -> JsValue {
    JsError::new(&e.to_string()).into()
}

/// Parse ABC text. Throws a `ParseError` object (`{ message, span }`).
#[wasm_bindgen(js_name = parseAbc)]
pub fn parse_abc(src: &str) -> Result<Ts<Score>, Ts<ParseError>> {
    match crate::abc::parse(src) {
        Ok(score) => score.into_ts().map_err(|e| {
            let error = ParseError {
                message: e.to_string(),
                span: crate::ir::Span { start: 0, end: 0 },
            };
            error.into_ts().expect("ParseError always serializes")
        }),
        Err(error) => Err(error.into_ts().expect("ParseError always serializes")),
    }
}

/// Emit ABC text.
#[wasm_bindgen(js_name = toAbc)]
pub fn to_abc(score: Ts<Score>) -> Result<String, JsValue> {
    let score: Score = score.to_rust().map_err(js_err)?;
    Ok(crate::abc::emit(&score))
}

/// Emit a MusicXML 4.0 document (score-partwise). Written only: chord
/// symbols and Roman numerals go out as `<harmony>`, other text as words.
#[wasm_bindgen(js_name = toMusicXml)]
pub fn to_music_xml(score: Ts<Score>) -> Result<String, JsValue> {
    let score: Score = score.to_rust().map_err(js_err)?;
    Ok(crate::musicxml::emit(&score))
}

/// Emit a Standard MIDI File (format 1): one track per part, repeats played
/// out, tied notes joined.
#[wasm_bindgen(js_name = toMidi)]
pub fn to_midi(score: Ts<Score>) -> Result<Vec<u8>, JsValue> {
    let score: Score = score.to_rust().map_err(js_err)?;
    Ok(crate::midi::emit(&score))
}

/// Parse a Standard MIDI File. `grid` is the quantise step as a note value
/// denominator (16 = sixteenth notes). Throws an `Error` with a message.
#[wasm_bindgen(js_name = parseMidi)]
pub fn parse_midi(bytes: &[u8], grid: u32) -> Result<Ts<Score>, JsValue> {
    let score = crate::midi::parse(bytes, grid).map_err(js_err)?;
    score.into_ts().map_err(js_err)
}

/// Every note of every part on one timeline in seconds, for playback.
#[wasm_bindgen(js_name = schedule)]
pub fn schedule_score(score: Ts<Score>) -> Result<Ts<Schedule>, JsValue> {
    let score: Score = score.to_rust().map_err(js_err)?;
    crate::schedule::schedule(&score).into_ts().map_err(js_err)
}

/// General MIDI instrument name for a program number 0–127.
#[wasm_bindgen(js_name = gmName)]
pub fn gm_name(program: u8) -> String {
    crate::gm::name(program).to_string()
}

/// MIDI note number of a spelled pitch (C4 = 60).
#[wasm_bindgen(js_name = pitchMidi)]
pub fn pitch_midi(pitch: Ts<Pitch>) -> Result<i32, JsValue> {
    let pitch: Pitch = pitch.to_rust().map_err(js_err)?;
    Ok(pitch.midi())
}

#[wasm_bindgen]
pub fn version() -> String {
    crate::VERSION.to_string()
}
