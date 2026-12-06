//! JavaScript bindings. IR values cross the boundary as plain JS objects whose
//! TypeScript types tsify generates from `ir.rs`.

use tsify::{Ts, Tsify};
use wasm_bindgen::prelude::*;

use crate::ir::{ParseError, Pitch, Score};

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
