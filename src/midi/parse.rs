//! MIDI front end: Standard MIDI File bytes -> Score IR.
//!
//! Each (track, channel) with notes becomes a part; its program change picks
//! the instrument and channel 10 marks drums. Note times are quantised to a
//! grid (`grid` = 16 means sixteenth notes). Overlapping notes are split into
//! up to `MAX_VOICES` voices; notes that cross a bar line are split and tied.
//! Every voice is padded with rests to the same number of whole measures, so
//! the parts line up.

use std::collections::{BTreeMap, HashMap};

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};

use crate::gm;
use crate::ir::*;

const MAX_VOICES: usize = 4;

/// A note in grid units.
struct RawNote {
    start: u32,
    end: u32,
    midi: i32,
}

/// (track, channel) -> its notes and program; BTreeMap keeps file order.
type Groups = BTreeMap<(usize, u8), (Vec<RawNote>, Option<u8>)>;

/// Notes sharing a start and an end: one note or chord.
struct Item {
    start: u32,
    end: u32,
    midis: Vec<i32>,
}

pub fn parse(bytes: &[u8], grid: u32) -> Result<Score, String> {
    let smf = Smf::parse(bytes).map_err(|e| format!("not a MIDI file: {e}"))?;
    let tpq = match smf.header.timing {
        Timing::Metrical(t) => t.as_int() as u64,
        Timing::Timecode(..) => return Err("SMPTE-timed MIDI files are not supported".into()),
    };
    if !matches!(grid, 4 | 8 | 12 | 16 | 24 | 32 | 48 | 64) {
        return Err(format!("unsupported grid 1/{grid}"));
    }

    let mut score = Score::default();
    let mut tempo = None;
    let mut meter = None;
    let mut key = None;
    let mut title = None;

    let mut groups = Groups::new();
    let mut names: HashMap<usize, String> = HashMap::new();
    let to_grid = |tick: u64| ((tick * grid as u64 + 2 * tpq) / (4 * tpq)) as u32;

    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut open: HashMap<(u8, u8), Vec<u64>> = HashMap::new();
        let mut programs: HashMap<u8, u8> = HashMap::new();
        for ev in track {
            tick += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    match message {
                        MidiMessage::NoteOn { key: k, vel } if vel.as_int() > 0 => {
                            open.entry((ch, k.as_int())).or_default().push(tick);
                        }
                        MidiMessage::NoteOn { key: k, .. }
                        | MidiMessage::NoteOff { key: k, .. } => {
                            let starts = open.entry((ch, k.as_int())).or_default();
                            if !starts.is_empty() {
                                let start = starts.remove(0);
                                push_note(
                                    &mut groups,
                                    &programs,
                                    ti,
                                    ch,
                                    k.as_int(),
                                    start,
                                    tick,
                                    &to_grid,
                                );
                            }
                        }
                        MidiMessage::ProgramChange { program } => {
                            programs.insert(ch, program.as_int());
                            if let Some(g) = groups.get_mut(&(ti, ch)) {
                                g.1.get_or_insert(program.as_int());
                            }
                        }
                        _ => {}
                    }
                }
                TrackEventKind::Meta(m) => match m {
                    MetaMessage::Tempo(us) if tempo.is_none() => {
                        let bpm = (60_000_000.0 / us.as_int().max(1) as f64).round() as u32;
                        tempo = Some(Tempo {
                            beat: Frac::new(1, 4),
                            bpm,
                        });
                    }
                    MetaMessage::TimeSignature(n, d, ..) if meter.is_none() && n > 0 && d < 7 => {
                        meter = Some(Meter {
                            num: n as u32,
                            den: 1 << d,
                        });
                    }
                    MetaMessage::KeySignature(f, minor)
                        if key.is_none() && (-7..=7).contains(&f) =>
                    {
                        key = Some(Key::from_fifths(f as i32, minor));
                    }
                    MetaMessage::TrackName(t) => {
                        let t = String::from_utf8_lossy(t).trim().to_string();
                        if !t.is_empty() {
                            if ti == 0 && title.is_none() && smf.tracks.len() > 1 {
                                title = Some(t.clone());
                            }
                            names.entry(ti).or_insert(t);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        // Notes never released end with the track.
        for ((ch, k), starts) in open {
            for start in starts {
                push_note(&mut groups, &programs, ti, ch, k, start, tick, &to_grid);
            }
        }
    }

    score.title = title;
    score.tempo = tempo;
    score.meter = meter.unwrap_or(Meter { num: 4, den: 4 });
    score.key = key.unwrap_or(score.key);
    let flats = score.key.fifths() < 0;

    // Measure length in grid units; the grid must divide the beat.
    let m = score.meter;
    let units = |num: u32, den: u32| (num as u64 * grid as u64).is_multiple_of(den as u64);
    if !units(m.num, m.den) {
        return Err(format!(
            "grid 1/{grid} does not fit meter {}/{}",
            m.num, m.den
        ));
    }
    let measure = m.num * grid / m.den;

    let mut parts: Vec<(Part, Vec<Vec<Item>>)> = Vec::new();
    for ((ti, ch), (mut notes, program)) in groups {
        if notes.is_empty() {
            continue;
        }
        notes.sort_by_key(|n| (n.start, n.end, n.midi));
        let percussion = ch == 9;
        let program = if percussion { 0 } else { program.unwrap_or(0) };
        let name = names.get(&ti).cloned().unwrap_or_else(|| {
            if percussion {
                "Drums".into()
            } else {
                gm::name(program).into()
            }
        });
        let mut part = Part::new(format!("P{}", parts.len() + 1));
        part.name = Some(name);
        part.instrument = Instrument {
            program,
            percussion,
        };
        parts.push((part, split_voices(notes)));
    }

    // Pad every voice to the same whole number of measures.
    let end = parts
        .iter()
        .flat_map(|(_, vs)| vs.iter().flatten())
        .map(|i| i.end)
        .max()
        .unwrap_or(0);
    let total = end.div_ceil(measure).max(1) * measure;
    for (mut part, voices) in parts {
        // Drum keys name sounds, not pitches: spell them one fixed way.
        let flats = flats && !part.instrument.percussion;
        part.voices = voices
            .iter()
            .map(|items| Voice {
                events: barify(items, measure, total, grid, flats),
                harmony: Vec::new(),
            })
            .collect();
        score.parts.push(part);
    }
    if score.parts.is_empty() {
        return Err("the MIDI file has no notes".into());
    }
    Ok(score)
}

#[allow(clippy::too_many_arguments)]
fn push_note(
    groups: &mut Groups,
    programs: &HashMap<u8, u8>,
    track: usize,
    ch: u8,
    key: u8,
    start: u64,
    end: u64,
    to_grid: &dyn Fn(u64) -> u32,
) {
    let s = to_grid(start);
    let e = to_grid(end).max(s + 1);
    let g = groups
        .entry((track, ch))
        .or_insert_with(|| (Vec::new(), programs.get(&ch).copied()));
    g.0.push(RawNote {
        start: s,
        end: e,
        midi: key as i32,
    });
}

/// Group notes into chords and deal them to voices.
///
/// Notes that start together form one chord lasting as long as its longest
/// note. A chord that starts while a voice is still sounding cuts that voice
/// short when the overlap is small (legato, or sloppy releases in a
/// transcription): at most half of the earlier chord. Only a real overlap opens
/// another voice.
fn split_voices(notes: Vec<RawNote>) -> Vec<Vec<Item>> {
    let mut items: Vec<Item> = Vec::new();
    for n in notes {
        match items.last_mut() {
            Some(it) if it.start == n.start => {
                it.end = it.end.max(n.end);
                if !it.midis.contains(&n.midi) {
                    it.midis.push(n.midi);
                }
            }
            _ => items.push(Item {
                start: n.start,
                end: n.end,
                midis: vec![n.midi],
            }),
        }
    }
    let mut voices: Vec<Vec<Item>> = Vec::new();
    for it in items {
        let end_of = |v: &Vec<Item>| v.last().map_or(0, |l| l.end);
        // A free voice, lowest first, so the main line stays in voice 1.
        if let Some(v) = (0..voices.len()).find(|&v| end_of(&voices[v]) <= it.start) {
            voices[v].push(it);
            continue;
        }
        // A voice whose last chord is mostly over: cut it.
        let legato = (0..voices.len()).find(|&v| {
            let last = voices[v].last().unwrap();
            2 * (last.end - it.start) <= last.end - last.start
        });
        let v = match legato {
            Some(v) => v,
            None if voices.len() < MAX_VOICES => {
                voices.push(vec![it]);
                continue;
            }
            // Every voice is busy: cut the one that ends first.
            None => (0..voices.len())
                .min_by_key(|&v| end_of(&voices[v]))
                .unwrap(),
        };
        voices[v].last_mut().unwrap().end = it.start;
        voices[v].push(it);
    }
    voices
}

/// Notes and rests with bar lines every `measure` units; ties across bars.
fn barify(items: &[Item], measure: u32, total: u32, grid: u32, flats: bool) -> Vec<Event> {
    let span = Span { start: 0, end: 0 };
    let mut out = Vec::new();
    let mut pos = 0u32;
    // Emit a sounding segment or rest from pos to `to`, splitting at bars.
    let fill = |out: &mut Vec<Event>, pos: &mut u32, to: u32, midis: Option<&[i32]>| {
        while *pos < to {
            let bar_end = (*pos / measure + 1) * measure;
            let seg_end = to.min(bar_end);
            let pieces = drawable(seg_end - *pos, grid);
            let last = pieces.len() - 1;
            for (i, units) in pieces.into_iter().enumerate() {
                let dur = Frac::new(units, grid);
                // Pieces of one segment are tied; the last ties on if the note
                // carries over the bar line.
                let tie = i < last || seg_end < to;
                out.push(match midis {
                    None => Event::Rest { dur, span },
                    Some([m]) => Event::Note {
                        pitch: Pitch::from_midi(*m, flats),
                        dur,
                        tie,
                        span,
                    },
                    Some(ms) => {
                        let mut ps: Vec<i32> = ms.to_vec();
                        ps.sort();
                        Event::Chord {
                            pitches: ps.iter().map(|&m| Pitch::from_midi(m, flats)).collect(),
                            dur,
                            tie,
                            span,
                        }
                    }
                });
            }
            *pos = seg_end;
            if pos.is_multiple_of(measure) {
                out.push(Event::Bar {
                    bar: if *pos >= total {
                        BarKind::End
                    } else {
                        BarKind::Single
                    },
                    span,
                });
            }
        }
    };
    for it in items {
        fill(&mut out, &mut pos, it.start, None);
        fill(&mut out, &mut pos, it.end, Some(&it.midis));
    }
    fill(&mut out, &mut pos, total, None);
    out
}

/// Split `units` grid steps into lengths one note symbol can show: plain or
/// dotted (1 or 3 times a power-of-two fraction of a whole note), longest
/// first. A length with no such piece (a triplet-grid step) stays whole.
fn drawable(units: u32, grid: u32) -> Vec<u32> {
    let symbol = |u: u32| {
        let f = Frac::new(u, grid);
        matches!(f.num, 1 | 3) && f.den.is_power_of_two() && f.den >= f.num.min(2)
    };
    let mut out = Vec::new();
    let mut rest = units;
    while rest > 0 {
        match (1..=rest).rev().find(|&u| symbol(u)) {
            Some(u) => {
                out.push(u);
                rest -= u;
            }
            None => {
                out.push(rest);
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::drawable;

    #[test]
    fn lengths_split_into_note_symbols() {
        // Sixteenth grid: 5 = quarter + sixteenth, 13 = dotted half + sixteenth.
        assert_eq!(drawable(5, 16), [4, 1]);
        assert_eq!(drawable(13, 16), [12, 1]);
        assert_eq!(drawable(11, 16), [8, 3]);
        assert_eq!(drawable(6, 16), [6]);
        assert_eq!(drawable(16, 16), [16]);
        // A whole-and-a-half bar in 6/4 is a dotted whole: 3/2.
        assert_eq!(drawable(24, 16), [24]);
        // Triplet grid: 1/12 has no symbol, so it is left alone.
        assert_eq!(drawable(1, 12), [1]);
        assert_eq!(drawable(3, 12), [3]);
    }
}
