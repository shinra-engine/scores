//! ABC back end: Score IR -> source text.

use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Div;

use crate::ir::*;

/// Bars per output line.
const BARS_PER_LINE: usize = 4;

pub fn emit(score: &Score) -> String {
    let unit = Frac::new(1, 8);
    let mut out = String::from("X:1\n");
    if let Some(t) = &score.title {
        let _ = writeln!(out, "T:{t}");
    }
    let m = score.meter;
    let _ = writeln!(out, "M:{}/{}", m.num, m.den);
    let _ = writeln!(out, "L:{}/{}", unit.num, unit.den);
    if let Some(q) = &score.tempo {
        let _ = writeln!(out, "Q:{}/{}={}", q.beat.num, q.beat.den, q.bpm);
    }
    // A lone default part needs no voice fields, so plain tunes stay plain.
    let simple = match score.parts.as_slice() {
        [p] => {
            p.id == "1"
                && p.name.is_none()
                && p.instrument == Instrument::PIANO
                && p.voices.len() <= 1
        }
        _ => false,
    };
    if !simple {
        for part in &score.parts {
            for v in 0..part.voices.len() {
                let _ = write!(out, "V:{}", voice_id(part, v));
                if let (0, Some(name)) = (v, &part.name) {
                    let _ = write!(out, " name=\"{}\"", name.replace('"', "'"));
                }
                out.push('\n');
            }
        }
    }
    let _ = writeln!(out, "K:{}", key_name(&score.key));

    // Beam within a beat: compound meters (6/8, 9/8 …) beat in dotted quarters.
    let beat = if m.den == 8 && m.num.is_multiple_of(3) && m.num > 3 {
        Frac::new(3, 8)
    } else {
        Frac::new(1, m.den)
    };
    for part in &score.parts {
        for (v, voice) in part.voices.iter().enumerate() {
            if !simple {
                let _ = writeln!(out, "V:{}", voice_id(part, v));
                if v == 0 && part.instrument.program != 0 {
                    let _ = writeln!(out, "%%MIDI program {}", part.instrument.program);
                }
                if v == 0 && part.instrument.percussion {
                    out.push_str("%%MIDI channel 10\n");
                }
            }
            let mut body = Emitter {
                key: &score.key,
                unit,
                acc: HashMap::new(),
                line: String::new(),
                pos: Frac::new(0, 1),
                beat,
                bars: 0,
                out: String::new(),
            };
            for e in &voice.events {
                body.event(e);
            }
            if !body.line.trim().is_empty() {
                body.out.push_str(body.line.trim_end());
                body.out.push('\n');
            }
            out += &body.out;
        }
    }
    out
}

/// ABC voice id: the part id, then `id_v2`, `id_v3` … for extra voices.
fn voice_id(part: &Part, v: usize) -> String {
    if v == 0 {
        part.id.clone()
    } else {
        format!("{}_v{}", part.id, v + 1)
    }
}

struct Emitter<'a> {
    key: &'a Key,
    unit: Frac,
    acc: HashMap<(Step, i8), i8>,
    line: String,
    /// Position inside the current measure.
    pos: Frac,
    beat: Frac,
    bars: usize,
    out: String,
}

impl Emitter<'_> {
    fn event(&mut self, e: &Event) {
        match e {
            Event::Bar { bar, .. } => {
                if !self.line.is_empty() && !self.line.ends_with(' ') {
                    self.line.push(' ');
                }
                self.line.push_str(bar_text(*bar));
                self.acc.clear();
                self.pos = Frac::new(0, 1);
                self.bars += 1;
                if self.bars.is_multiple_of(BARS_PER_LINE) {
                    self.out.push_str(self.line.trim_end());
                    self.out.push('\n');
                    self.line.clear();
                } else {
                    self.line.push(' ');
                }
            }
            Event::Note {
                pitch, dur, tie, ..
            } => {
                self.space_before();
                let p = self.pitch(pitch);
                self.line.push_str(&p);
                self.length(*dur, *tie);
            }
            Event::Chord {
                pitches, dur, tie, ..
            } => {
                self.space_before();
                self.line.push('[');
                for p in pitches {
                    let s = self.pitch(p);
                    self.line.push_str(&s);
                }
                self.line.push(']');
                self.length(*dur, *tie);
            }
            Event::Rest { dur, .. } => {
                self.space_before();
                self.line.push('z');
                self.length(*dur, false);
            }
        }
    }

    /// Break beams at beat boundaries.
    fn space_before(&mut self) {
        let at_beat = (self.pos.num as u64 * self.beat.den as u64)
            .is_multiple_of(self.beat.num as u64 * self.pos.den as u64);
        if at_beat && !self.line.is_empty() && !self.line.ends_with(' ') {
            self.line.push(' ');
        }
    }

    fn length(&mut self, dur: Frac, tie: bool) {
        let r = dur.div(self.unit);
        match (r.num, r.den) {
            (1, 1) => {}
            (n, 1) => {
                let _ = write!(self.line, "{n}");
            }
            (1, 2) => self.line.push('/'),
            (1, d) => {
                let _ = write!(self.line, "/{d}");
            }
            (n, d) => {
                let _ = write!(self.line, "{n}/{d}");
            }
        }
        if tie {
            self.line.push('-');
        }
        self.pos = self.pos + dur;
    }

    fn pitch(&mut self, p: &Pitch) -> String {
        let mut s = String::new();
        let implied = self
            .acc
            .get(&(p.step, p.octave))
            .copied()
            .unwrap_or_else(|| self.key.alter_for(p.step));
        if p.alter != implied {
            match p.alter {
                0 => s.push('='),
                a if a > 0 => s.extend(std::iter::repeat_n('^', a as usize)),
                a => s.extend(std::iter::repeat_n('_', (-a) as usize)),
            }
            self.acc.insert((p.step, p.octave), p.alter);
        }
        let letter = p.step.letter();
        if p.octave >= 5 {
            s.push(letter.to_ascii_lowercase());
            s.extend(std::iter::repeat_n('\'', (p.octave - 5) as usize));
        } else {
            s.push(letter);
            s.extend(std::iter::repeat_n(',', (4 - p.octave) as usize));
        }
        s
    }
}

fn bar_text(b: BarKind) -> &'static str {
    match b {
        BarKind::Single => "|",
        BarKind::Double => "||",
        BarKind::End => "|]",
        BarKind::Start => "[|",
        BarKind::RepeatStart => "|:",
        BarKind::RepeatEnd => ":|",
        BarKind::RepeatBoth => "::",
    }
}

fn key_name(k: &Key) -> String {
    let acc = match k.alter {
        1 => "#",
        -1 => "b",
        _ => "",
    };
    let mode = match k.mode {
        Mode::Major => "",
        Mode::Minor => "m",
        Mode::Ionian => "ion",
        Mode::Dorian => "dor",
        Mode::Phrygian => "phr",
        Mode::Lydian => "lyd",
        Mode::Mixolydian => "mix",
        Mode::Aeolian => "aeo",
        Mode::Locrian => "loc",
    };
    format!("{}{acc}{mode}", k.tonic.letter())
}
