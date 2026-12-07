//! MIDI back end: Score IR -> Standard MIDI File (format 1).
//!
//! Track 0 holds the title, tempo, meter and key; each part gets its own
//! track with its name and program, on its own channel (drums on channel 10).
//! Lengths are exact: 480 ticks a quarter note. Repeats are played out and
//! tied notes are joined, as in playback.

use std::collections::HashMap;

use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

use crate::ir::*;
use crate::schedule::play_order;

/// Ticks per quarter note.
const PPQ: u32 = 480;
const VELOCITY: u8 = 90;

/// The score as the bytes of a Standard MIDI File.
pub fn emit(score: &Score) -> Vec<u8> {
    let title = score.title.clone().unwrap_or_default();
    let names: Vec<String> = score
        .parts
        .iter()
        .map(|p| p.name.clone().unwrap_or_default())
        .collect();

    let mut tracks = vec![conductor(score, &title)];
    let mut channel = 0u8;
    for (part, name) in score.parts.iter().zip(&names) {
        let ch = if part.instrument.percussion {
            9
        } else {
            // Channels in turn (0-based here), leaving 9 (channel 10) to drums.
            let c = channel;
            channel = match channel + 1 {
                9 => 10,
                16 => 0,
                n => n,
            };
            c
        };
        tracks.push(part_track(part, name, ch));
    }

    let smf = Smf {
        header: Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQ as u16))),
        tracks,
    };
    let mut out = Vec::new();
    smf.write(&mut out).expect("writing to a Vec cannot fail");
    out
}

fn ev(delta: u32, kind: TrackEventKind<'_>) -> TrackEvent<'_> {
    TrackEvent {
        delta: u28::new(delta),
        kind,
    }
}

fn end() -> TrackEvent<'static> {
    ev(0, TrackEventKind::Meta(MetaMessage::EndOfTrack))
}

/// Title, tempo, meter and key.
fn conductor<'a>(score: &Score, title: &'a str) -> Vec<TrackEvent<'a>> {
    let mut t = Vec::new();
    if !title.is_empty() {
        t.push(ev(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(title.as_bytes())),
        ));
    }
    if let Some(tempo) = &score.tempo {
        // Microseconds per quarter note.
        let quarters =
            tempo.bpm.max(1) as f64 * 4.0 * tempo.beat.num as f64 / tempo.beat.den as f64;
        let us = (60_000_000.0 / quarters).round() as u32;
        t.push(ev(
            0,
            TrackEventKind::Meta(MetaMessage::Tempo(u24::new(us.min(0xFF_FFFF)))),
        ));
    }
    let m = score.meter;
    if m.den.is_power_of_two() && m.num <= 255 {
        t.push(ev(
            0,
            TrackEventKind::Meta(MetaMessage::TimeSignature(
                m.num as u8,
                m.den.trailing_zeros() as u8,
                24,
                8,
            )),
        ));
    }
    let minor = matches!(score.key.mode, Mode::Minor | Mode::Aeolian);
    // MIDI keys go up to seven sharps or flats.
    let fifths = score.key.fifths().clamp(-7, 7) as i8;
    t.push(ev(
        0,
        TrackEventKind::Meta(MetaMessage::KeySignature(fifths, minor)),
    ));
    t.push(end());
    t
}

/// Ticks for a length in whole notes, rounded to the nearest tick.
fn ticks(f: Frac) -> u64 {
    (f.num as u64 * 4 * PPQ as u64 * 2 + f.den as u64) / (2 * f.den as u64)
}

/// One part: its name, program and every note of every voice.
fn part_track<'a>(part: &Part, name: &'a str, ch: u8) -> Vec<TrackEvent<'a>> {
    let channel = u4::new(ch);
    let mut t = Vec::new();
    if !name.is_empty() {
        t.push(ev(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(name.as_bytes())),
        ));
    }
    if !part.instrument.percussion {
        t.push(ev(
            0,
            TrackEventKind::Midi {
                channel,
                message: MidiMessage::ProgramChange {
                    program: u7::new(part.instrument.program & 0x7F),
                },
            },
        ));
    }

    // (tick, on?, key): every note's start and end.
    let mut marks: Vec<(u64, bool, u8)> = Vec::new();
    for voice in &part.voices {
        for (start, end, key) in notes(voice) {
            marks.push((start, true, key));
            marks.push((end, false, key));
        }
    }
    // At one tick, notes end before others start.
    marks.sort_by_key(|&(tick, on, key)| (tick, on, key));

    let mut now = 0u64;
    for (tick, on, key) in marks {
        let delta = (tick - now) as u32;
        now = tick;
        let key = u7::new(key);
        let message = if on {
            MidiMessage::NoteOn {
                key,
                vel: u7::new(VELOCITY),
            }
        } else {
            MidiMessage::NoteOff {
                key,
                vel: u7::new(0),
            }
        };
        t.push(ev(delta, TrackEventKind::Midi { channel, message }));
    }
    t.push(end());
    t
}

/// A voice's notes as (start, end, key) in ticks, repeats played out and
/// tied notes joined.
fn notes(voice: &Voice) -> Vec<(u64, u64, u8)> {
    let mut out: Vec<(u64, u64, u8)> = Vec::new();
    let mut t = Frac::new(0, 1);
    // Notes whose tie is still open: key -> index in `out`.
    let mut open: HashMap<u8, usize> = HashMap::new();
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
        let (start, stop) = (ticks(t), ticks(t + dur));
        let mut still_open = HashMap::new();
        for p in pitches {
            let Ok(key) = u8::try_from(p.midi()) else {
                continue;
            };
            if key > 127 {
                continue;
            }
            let idx = match open.remove(&key) {
                Some(idx) => {
                    out[idx].1 = stop;
                    idx
                }
                None => {
                    out.push((start, stop, key));
                    out.len() - 1
                }
            };
            if tie {
                still_open.insert(key, idx);
            }
        }
        open = still_open;
        t = t + dur;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::ticks;
    use crate::ir::Frac;

    #[test]
    fn lengths_are_exact_ticks() {
        assert_eq!(ticks(Frac::new(1, 4)), 480);
        assert_eq!(ticks(Frac::new(3, 8)), 720);
        assert_eq!(ticks(Frac::new(1, 1)), 1920);
        // Off the power-of-two grid: the nearest tick.
        assert_eq!(ticks(Frac::new(1, 12)), 160);
    }
}
