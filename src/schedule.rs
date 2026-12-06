//! Playback back end: Score IR -> notes on a timeline in seconds.
//!
//! Every voice of every part is laid out from time 0, so parts line up.
//! Repeats (`|: … :|`, `::`) play twice; tied notes become one long note.

use std::collections::HashMap;

use crate::ir::*;

/// Default tempo when the score has none: quarter = 120.
const DEFAULT_TEMPO: Tempo = Tempo {
    beat: Frac { num: 1, den: 4 },
    bpm: 120,
};
const VELOCITY: u8 = 90;

pub fn schedule(score: &Score) -> Schedule {
    let tempo = score.tempo.clone().unwrap_or(DEFAULT_TEMPO);
    // Seconds per whole note.
    let whole = 60.0 / tempo.bpm.max(1) as f64 * tempo.beat.den as f64 / tempo.beat.num as f64;
    let seconds = |f: Frac| f.num as f64 / f.den as f64 * whole;

    let mut notes: Vec<ScheduledNote> = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        for (vi, voice) in part.voices.iter().enumerate() {
            let mut t = Frac::new(0, 1);
            // Notes whose tie is still open, by MIDI number -> index in `notes`.
            let mut open: HashMap<i32, usize> = HashMap::new();
            for i in play_order(&voice.events) {
                let (pitches, dur, tie): (&[Pitch], Frac, bool) = match &voice.events[i] {
                    Event::Note {
                        pitch, dur, tie, ..
                    } => (std::slice::from_ref(pitch), *dur, *tie),
                    Event::Chord {
                        pitches, dur, tie, ..
                    } => (pitches, *dur, *tie),
                    Event::Rest { dur, .. } => {
                        open.clear();
                        t = t + *dur;
                        continue;
                    }
                    Event::Bar { .. } => continue,
                };
                let mut still_open = HashMap::new();
                for p in pitches {
                    let midi = p.midi();
                    let idx = match open.remove(&midi) {
                        Some(idx) => {
                            notes[idx].dur += seconds(dur);
                            idx
                        }
                        None => {
                            notes.push(ScheduledNote {
                                part: pi as u32,
                                voice: vi as u32,
                                event: i as u32,
                                midi,
                                start: seconds(t),
                                dur: seconds(dur),
                                velocity: VELOCITY,
                            });
                            notes.len() - 1
                        }
                    };
                    if tie {
                        still_open.insert(midi, idx);
                    }
                }
                open = still_open;
                t = t + dur;
            }
        }
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.part.cmp(&b.part)));
    let duration = notes.iter().map(|n| n.start + n.dur).fold(0.0, f64::max);
    Schedule { notes, duration }
}

/// Event indices in playing order, with repeats expanded once.
pub fn play_order(events: &[Event]) -> Vec<usize> {
    let mut order = Vec::with_capacity(events.len());
    let mut from = 0;
    let mut repeated = vec![false; events.len()];
    let mut i = 0;
    while i < events.len() {
        order.push(i);
        if let Event::Bar { bar, .. } = &events[i] {
            match bar {
                BarKind::RepeatStart => from = i + 1,
                BarKind::RepeatEnd | BarKind::RepeatBoth if !repeated[i] => {
                    repeated[i] = true;
                    i = from;
                    continue;
                }
                BarKind::RepeatEnd | BarKind::RepeatBoth => from = i + 1,
                _ => {}
            }
        }
        i += 1;
    }
    order
}
