//! ABC front end: source text -> Score IR.
//!
//! Supported: header fields X T M L Q K; voices (`V:` lines and `[V:…]`,
//! `name="…"`, octave clefs `clef=bass-8` / `treble-8`), instruments
//! (`%%MIDI program N`, `%%MIDI channel 10` for drums), drum places
//! (`%%percmap <note> <GM key>`); notes with accidentals, octave marks and
//! lengths; rests; chords; ties; broken rhythm (`>` `<`); bar lines and
//! repeats. Decorations, chord symbols, slurs, grace notes and lyric lines are
//! skipped. Anything that would
//! change the music in a way the IR cannot hold yet (tuplets, other inline
//! fields, variant endings, mid-tune M/L/K/Q) is a `ParseError` rather than
//! silently wrong.
//!
//! Each voice id is a part. Ids `X_v2`, `X_v3` … are extra voices of part `X`
//! (the convention the emitter writes for multi-voice parts).

use std::collections::HashMap;
use std::ops::Mul;

use crate::ir::*;

pub fn parse(src: &str) -> Result<Score, ParseError> {
    Parser::new(src).run()
}

struct Parser {
    chars: Vec<char>,
    /// UTF-16 offset of each char index (len + 1 entries).
    u16: Vec<u32>,
    pos: usize,
    unit: Frac,
    key: Key,
    measure_acc: HashMap<(Step, i8), i8>,
    parts: Vec<Part>,
    /// Current (part, voice).
    cur: Option<(usize, usize)>,
    /// Length factor a preceding `>`/`<` left for the next note.
    pending_broken: Option<Frac>,
    /// `%%percmap`: written note -> GM drum key, for percussion parts.
    percmap: HashMap<String, u8>,
    /// Octaves a voice's notes are written above their sound (`clef=bass-8`).
    written_up: HashMap<(usize, usize), i8>,
    /// Chord symbols and annotations waiting for the note they are written on.
    pending_harmony: Vec<(Place, String, Harmony, Span)>,
}

fn is_field_start(c: &[char]) -> bool {
    c.len() >= 2 && c[0].is_ascii_alphabetic() && c[1] == ':'
}

impl Parser {
    fn new(src: &str) -> Self {
        let chars: Vec<char> = src.chars().collect();
        let mut u16 = Vec::with_capacity(chars.len() + 1);
        let mut off = 0u32;
        for c in &chars {
            u16.push(off);
            off += c.len_utf16() as u32;
        }
        u16.push(off);
        Parser {
            chars,
            u16,
            pos: 0,
            unit: Frac::new(1, 8),
            key: Key {
                tonic: Step::C,
                alter: 0,
                mode: Mode::Major,
            },
            measure_acc: HashMap::new(),
            parts: Vec::new(),
            cur: None,
            pending_broken: None,
            percmap: HashMap::new(),
            written_up: HashMap::new(),
            pending_harmony: Vec::new(),
        }
    }

    fn span(&self, start: usize, end: usize) -> Span {
        Span {
            start: self.u16[start],
            end: self.u16[end],
        }
    }

    fn err<T>(&self, msg: impl Into<String>, start: usize, end: usize) -> Result<T, ParseError> {
        Err(ParseError {
            message: msg.into(),
            span: self.span(start, end.max(start + 1).min(self.chars.len())),
        })
    }

    /// Part and voice for an ABC voice id, created on first use.
    fn slot(&mut self, id: &str) -> (usize, usize) {
        let (base, n) = match id.rsplit_once("_v") {
            Some((b, n)) if !b.is_empty() => match n.parse::<usize>() {
                Ok(n) if n >= 2 => (b, n - 1),
                _ => (id, 0),
            },
            _ => (id, 0),
        };
        let p = match self.parts.iter().position(|p| p.id == base) {
            Some(p) => p,
            None => {
                self.parts.push(Part::new(base));
                self.parts.len() - 1
            }
        };
        let voices = &mut self.parts[p].voices;
        while voices.len() <= n {
            voices.push(Voice::default());
        }
        (p, n)
    }

    fn current(&mut self) -> (usize, usize) {
        match self.cur {
            Some(c) => c,
            None => {
                let c = self.slot("1");
                self.cur = Some(c);
                c
            }
        }
    }

    fn events(&mut self) -> &mut Vec<Event> {
        let (p, v) = self.current();
        &mut self.parts[p].voices[v].events
    }

    /// `V:id name="…" clef=…` (the text after `V:`).
    fn voice_field(&mut self, value: &str, start: usize, end: usize) -> Result<(), ParseError> {
        if self.pending_broken.is_some() {
            return self.err(
                "broken rhythm needs a following note in the same voice",
                start,
                end,
            );
        }
        let mut words = value.split_whitespace();
        let Some(id) = words.next() else {
            return self.err("V: needs a voice id", start, end);
        };
        let slot = self.slot(id);
        self.cur = Some(slot);
        self.measure_acc.clear();
        if let Some(name) = attr(value, "name").or_else(|| attr(value, "nm")) {
            self.parts[slot.0].name = Some(name);
        }
        // An octave clef: `bass-8` sounds an octave below what is written.
        if let Some(clef) = attr(value, "clef") {
            let up = if clef.ends_with("-8") || clef.ends_with("_8") {
                1
            } else if clef.ends_with("+8") || clef.ends_with("^8") {
                -1
            } else {
                0
            };
            self.written_up.insert(slot, up);
        }
        Ok(())
    }

    /// `%%percmap <note> <GM key> [head]`: where a drum sound is written.
    fn percmap_directive(
        &mut self,
        line: &str,
        start: usize,
        end: usize,
    ) -> Result<(), ParseError> {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            [_, note, key, ..] => match key.parse::<u8>() {
                Ok(k) if k < 128 => {
                    self.percmap.insert(note.to_string(), k);
                    Ok(())
                }
                _ => self.err("%%percmap needs a General MIDI drum key number", start, end),
            },
            _ => self.err("%%percmap needs a note and a drum key", start, end),
        }
    }

    /// `%%MIDI program [channel] N` / `%%MIDI channel N` for the current part.
    fn midi_directive(&mut self, line: &str, start: usize, end: usize) -> Result<(), ParseError> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let last = words.last().and_then(|w| w.parse::<u32>().ok());
        let (p, _) = self.current();
        match (words.get(1).copied(), last) {
            (Some("program"), Some(n)) if n < 128 => self.parts[p].instrument.program = n as u8,
            (Some("channel"), Some(n)) => self.parts[p].instrument.percussion = n == 10,
            (Some("program" | "channel"), _) => {
                return self.err(format!("bad `{line}`"), start, end);
            }
            _ => {} // other %%MIDI directives do not change the IR
        }
        Ok(())
    }

    fn push(&mut self, e: Event) {
        let bar = matches!(e, Event::Bar { .. });
        let events = self.events();
        events.push(e);
        let event = (events.len() - 1) as u32;
        // Text before a bar line waits for the next note or rest.
        if bar || self.pending_harmony.is_empty() {
            return;
        }
        let (p, v) = self.current();
        let marks = std::mem::take(&mut self.pending_harmony);
        self.parts[p].voices[v]
            .harmony
            .extend(
                marks
                    .into_iter()
                    .map(|(place, text, harmony, span)| HarmonyMark {
                        event,
                        place,
                        text,
                        harmony,
                        span,
                    }),
            );
    }

    /// `"…"`: a chord symbol, or an annotation placed by its first character.
    fn harmony(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.skip_to('"', "chord symbol")?;
        let text: String = self.chars[start + 1..self.pos - 1].iter().collect();
        let (place, body) = match text.chars().next() {
            Some('^') => (Place::Above, &text[1..]),
            Some('_') => (Place::Below, &text[1..]),
            Some('<') => (Place::Left, &text[1..]),
            Some('>') => (Place::Right, &text[1..]),
            Some('@') => (Place::Free, &text[1..]),
            _ => (Place::Chord, text.as_str()),
        };
        let harmony = crate::harmony::parse(body, &self.key);
        let span = self.span(start, self.pos);
        self.pending_harmony
            .push((place, body.to_string(), harmony, span));
        Ok(())
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn peek_at(&self, n: usize) -> Option<char> {
        self.chars.get(self.pos + n).copied()
    }

    fn line_end(&self, from: usize) -> usize {
        let mut i = from;
        while i < self.chars.len() && self.chars[i] != '\n' {
            i += 1;
        }
        i
    }

    /// Field value without the `%` comment, trimmed.
    fn field_value(&self, start: usize, end: usize) -> String {
        let s: String = self.chars[start..end].iter().collect();
        s.split('%').next().unwrap_or("").trim().to_string()
    }

    fn run(mut self) -> Result<Score, ParseError> {
        let mut score = Score::default();
        let mut unit: Option<Frac> = None;
        let mut tempo_src: Option<(String, usize, usize)> = None;
        let mut has_key = false;

        // ---- header ----
        while self.pos < self.chars.len() {
            let start = self.pos;
            let end = self.line_end(start);
            let line = &self.chars[start..end];
            let first = line.iter().position(|c| !c.is_whitespace());
            self.pos = (end + 1).min(self.chars.len());
            let Some(first) = first else { continue };
            let text: String = line[first..].iter().collect();
            if text.starts_with("%%MIDI") {
                self.midi_directive(&text[2..], start, end)?;
                continue;
            }
            if text.starts_with("%%percmap") {
                self.percmap_directive(&text, start, end)?;
                continue;
            }
            if line[first] == '%' {
                continue;
            }
            if !is_field_start(&line[first..]) {
                return self.err(
                    "expected a header field; the tune header must end with K:",
                    start + first,
                    end,
                );
            }
            let v0 = start + first + 2;
            let value = self.field_value(v0, end);
            match line[first] {
                'T' if score.title.is_none() => score.title = Some(value),
                'M' => {
                    score.meter = parse_meter(&value)
                        .ok_or(())
                        .or_else(|_| self.err(format!("unsupported meter `{value}`"), v0, end))?
                }
                'L' => {
                    unit = Some(
                        parse_frac(&value)
                            .ok_or(())
                            .or_else(|_| self.err(format!("bad unit length `{value}`"), v0, end))?,
                    )
                }
                'Q' => tempo_src = Some((value, v0, end)),
                'K' => {
                    score.key = parse_key(&value).or_else(|m| self.err(m, v0, end))?;
                    has_key = true;
                    break;
                }
                'V' => self.voice_field(&value, v0, end)?,
                _ => {}
            }
        }
        if !has_key {
            return self.err("missing K: field", 0, self.chars.len());
        }

        let m = score.meter;
        self.unit = unit.unwrap_or(if 4 * m.num < 3 * m.den {
            Frac::new(1, 16)
        } else {
            Frac::new(1, 8)
        });
        self.key = score.key.clone();
        if let Some((q, s, e)) = tempo_src {
            score.tempo = Some(
                parse_tempo(&q, self.unit)
                    .ok_or(())
                    .or_else(|_| self.err(format!("unsupported tempo `{q}`"), s, e))?,
            );
        }

        // ---- body ---- (music before any V: goes to the first declared voice)
        if !self.parts.is_empty() {
            self.cur = Some((0, 0));
        }
        self.body()?;
        self.current();
        score.parts = self.parts;
        Ok(score)
    }

    fn at_line_start(&self) -> bool {
        self.pos == 0 || self.chars[self.pos - 1] == '\n'
    }

    fn skip_to(&mut self, close: char, what: &str) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos += 1;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == close {
                return Ok(());
            }
        }
        self.err(format!("unterminated {what}"), start, start + 1)
    }

    fn body(&mut self) -> Result<(), ParseError> {
        while let Some(c) = self.peek() {
            let start = self.pos;
            if self.at_line_start() && is_field_start(&self.chars[self.pos..]) {
                let end = self.line_end(start);
                if c == 'V' {
                    let value = self.field_value(start + 2, end);
                    self.voice_field(&value, start + 2, end)?;
                    self.pos = end;
                    continue;
                }
                if "MLKQPUm".contains(c) {
                    return self.err(
                        format!("`{c}:` inside the tune is not supported yet"),
                        start,
                        end,
                    );
                }
                self.pos = end;
                continue;
            }
            match c {
                c if c.is_whitespace() => self.pos += 1,
                '%' => {
                    let end = self.line_end(start);
                    let text: String = self.chars[start..end].iter().collect();
                    if self.at_line_start() && text.starts_with("%%MIDI") {
                        self.midi_directive(&text[2..], start, end)?;
                    }
                    if self.at_line_start() && text.starts_with("%%percmap") {
                        self.percmap_directive(&text, start, end)?;
                    }
                    self.pos = end;
                }
                '\\' | '`' | ')' | '.' | '~' | 'H' | 'L' | 'M' | 'O' | 'P' | 'S' | 'T' | 'u'
                | 'v' => self.pos += 1,
                '"' => self.harmony()?,
                '!' => self.skip_to('!', "decoration")?,
                '+' => self.skip_to('+', "decoration")?,
                '{' => self.skip_to('}', "grace notes")?,
                '(' => {
                    if self.peek_at(1).is_some_and(|d| d.is_ascii_digit()) {
                        return self.err("tuplets are not supported yet", start, start + 2);
                    }
                    self.pos += 1;
                }
                '|' | ':' => self.bar()?,
                '[' => match self.peek_at(1) {
                    Some('|') => self.bar()?,
                    Some(d) if d.is_ascii_digit() => {
                        return self.err("variant endings are not supported yet", start, start + 2);
                    }
                    Some('V') if self.peek_at(2) == Some(':') => {
                        let Some(close) = self.chars[start..].iter().position(|&c| c == ']') else {
                            return self.err("unterminated inline field", start, start + 3);
                        };
                        let end = start + close;
                        let value: String = self.chars[start + 3..end].iter().collect();
                        self.voice_field(value.trim(), start + 3, end)?;
                        self.pos = end + 1;
                    }
                    Some(l) if l.is_ascii_alphabetic() && self.peek_at(2) == Some(':') => {
                        return self.err("inline fields are not supported yet", start, start + 3);
                    }
                    _ => self.chord()?,
                },
                '^' | '_' | '=' | 'A'..='G' | 'a'..='g' => {
                    let (pitch, dur, tie) = self.note()?;
                    let dur = self.apply_broken(dur);
                    self.push(Event::Note {
                        pitch,
                        dur,
                        tie,
                        span: self.span(start, self.pos),
                    });
                    self.broken_rhythm()?;
                }
                'z' | 'x' => {
                    self.pos += 1;
                    let dur = self.length()?;
                    let dur = self.apply_broken(self.unit.mul(dur));
                    self.push(Event::Rest {
                        dur,
                        span: self.span(start, self.pos),
                    });
                    self.broken_rhythm()?;
                }
                'Z' | 'X' => {
                    return self.err(
                        "multi-measure rests are not supported yet",
                        start,
                        start + 1,
                    );
                }
                _ => return self.err(format!("unexpected `{c}`"), start, start + 1),
            }
        }
        if let Some(_f) = self.pending_broken {
            let n = self.chars.len();
            return self.err(
                "broken rhythm needs a following note",
                n.saturating_sub(1),
                n,
            );
        }
        Ok(())
    }

    fn bar(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let two: String = self.chars[self.pos..(self.pos + 2).min(self.chars.len())]
            .iter()
            .collect();
        let (bar, len) = match two.as_str() {
            "::" => (BarKind::RepeatBoth, 2),
            ":|" => (BarKind::RepeatEnd, 2),
            "|:" => (BarKind::RepeatStart, 2),
            "||" => (BarKind::Double, 2),
            "|]" => (BarKind::End, 2),
            "[|" => (BarKind::Start, 2),
            _ if two.starts_with('|') => (BarKind::Single, 1),
            _ => return self.err("stray `:`", start, start + 1),
        };
        self.pos += len;
        if self.peek().is_some_and(|d| d.is_ascii_digit()) {
            return self.err("variant endings are not supported yet", start, self.pos + 1);
        }
        self.measure_acc.clear();
        self.push(Event::Bar {
            bar,
            span: self.span(start, self.pos),
        });
        Ok(())
    }

    /// Accidentals, letter, octave marks, length, tie.
    fn note(&mut self) -> Result<(Pitch, Frac, bool), ParseError> {
        let start = self.pos;
        let mut explicit: Option<i8> = None;
        while let Some(c @ ('^' | '_' | '=')) = self.peek() {
            let a = explicit.unwrap_or(0);
            explicit = Some(match c {
                '^' => a + 1,
                '_' => a - 1,
                _ => 0,
            });
            self.pos += 1;
        }
        let Some(letter) = self.peek().filter(|c| matches!(c, 'A'..='G' | 'a'..='g')) else {
            return self.err("accidental must be followed by a note", start, self.pos + 1);
        };
        self.pos += 1;
        let step = Step::from_letter(letter).unwrap();
        let mut octave: i8 = if letter.is_ascii_uppercase() { 4 } else { 5 };
        while let Some(c @ ('\'' | ',')) = self.peek() {
            octave += if c == '\'' { 1 } else { -1 };
            self.pos += 1;
        }
        // A percussion part's note names a drum through %%percmap.
        let written: String = self.chars[start..self.pos].iter().collect();
        let voice = self.current();
        if self.parts[voice.0].instrument.percussion
            && let Some(&key) = self.percmap.get(&written)
        {
            let dur = self.unit.mul(self.length()?);
            let tie = self.tie();
            return Ok((Pitch::from_midi(key as i32, false), dur, tie));
        }
        let octave = octave - self.written_up.get(&voice).copied().unwrap_or(0);
        let alter = match explicit {
            Some(a) => {
                self.measure_acc.insert((step, octave), a);
                a
            }
            None => self
                .measure_acc
                .get(&(step, octave))
                .copied()
                .unwrap_or_else(|| self.key.alter_for(step)),
        };
        let dur = self.unit.mul(self.length()?);
        let tie = self.tie();
        Ok((
            Pitch {
                step,
                alter,
                octave,
            },
            dur,
            tie,
        ))
    }

    fn tie(&mut self) -> bool {
        if self.peek() == Some('-') {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn chord(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        self.pos += 1;
        let mut pitches = Vec::new();
        let mut inner: Option<Frac> = None;
        let mut tie = false;
        loop {
            match self.peek() {
                Some(']') => {
                    self.pos += 1;
                    break;
                }
                Some(c) if c.is_whitespace() => self.pos += 1,
                Some('^' | '_' | '=' | 'A'..='G' | 'a'..='g') => {
                    let (p, d, t) = self.note()?;
                    inner.get_or_insert(d);
                    tie |= t;
                    pitches.push(p);
                }
                Some(c) => {
                    return self.err(format!("unexpected `{c}` in chord"), self.pos, self.pos + 1);
                }
                None => return self.err("unterminated chord", start, start + 1),
            }
        }
        let Some(inner) = inner else {
            return self.err("empty chord", start, self.pos);
        };
        let len = self.length()?;
        let dur = self.apply_broken(inner.mul(len));
        tie |= self.tie();
        self.push(Event::Chord {
            pitches,
            dur,
            tie,
            span: self.span(start, self.pos),
        });
        self.broken_rhythm()
    }

    fn digits(&mut self) -> Option<u32> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        (self.pos > start).then(|| {
            self.chars[start..self.pos]
                .iter()
                .collect::<String>()
                .parse()
                .unwrap_or(u32::MAX)
        })
    }

    /// Length multiplier: `2`, `/`, `//`, `/4`, `3/2` …
    fn length(&mut self) -> Result<Frac, ParseError> {
        let start = self.pos;
        let num = self.digits().unwrap_or(1);
        let mut den = 1u32;
        while self.peek() == Some('/') {
            self.pos += 1;
            den = den.saturating_mul(self.digits().unwrap_or(2));
        }
        if num == 0 || num > 4096 || den > 4096 {
            return self.err("unsupported note length", start, self.pos);
        }
        Ok(Frac::new(num, den))
    }

    /// `>` / `<` after a note: lengthen/shorten it and leave the opposite
    /// factor for the next note.
    fn broken_rhythm(&mut self) -> Result<(), ParseError> {
        let start = self.pos;
        let Some(c @ ('>' | '<')) = self.peek() else {
            return Ok(());
        };
        let mut n = 0u32;
        while self.peek() == Some(c) {
            n += 1;
            self.pos += 1;
        }
        if n > 3 {
            return self.err("too many broken-rhythm marks", start, self.pos);
        }
        // `>` × n: this note gets 2 - 1/2^n, the next 1/2^n.
        let short = Frac::new(1, 1 << n);
        let long = Frac::new((2 << n) - 1, 1 << n);
        let (this, next) = if c == '>' {
            (long, short)
        } else {
            (short, long)
        };
        let last = self.events().last_mut().unwrap();
        match last {
            Event::Note { dur, .. } | Event::Chord { dur, .. } | Event::Rest { dur, .. } => {
                *dur = dur.mul(this)
            }
            Event::Bar { .. } => unreachable!(),
        }
        self.pending_broken = Some(next);
        Ok(())
    }

    fn apply_broken(&mut self, dur: Frac) -> Frac {
        match self.pending_broken.take() {
            Some(f) => dur.mul(f),
            None => dur,
        }
    }
}

pub(crate) fn parse_frac(s: &str) -> Option<Frac> {
    let (a, b) = s.trim().split_once('/')?;
    let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    (a > 0 && b > 0).then(|| Frac::new(a, b))
}

fn parse_meter(s: &str) -> Option<Meter> {
    match s.trim() {
        "C" => Some(Meter { num: 4, den: 4 }),
        "C|" => Some(Meter { num: 2, den: 2 }),
        "none" | "" => Some(Meter { num: 4, den: 4 }),
        v => {
            let (a, b) = v.split_once('/')?;
            let (num, den) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
            (num > 0 && den > 0).then_some(Meter { num, den })
        }
    }
}

/// `1/4=120`, `"Allegro" 3/8=60`, or the legacy bare `120` (beat = unit).
fn parse_tempo(s: &str, unit: Frac) -> Option<Tempo> {
    let mut rest = s.to_string();
    while let Some(a) = rest.find('"') {
        let b = rest[a + 1..].find('"')? + a + 1;
        rest.replace_range(a..=b, "");
    }
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    match rest.split_once('=') {
        Some((beat, bpm)) => {
            let beat = parse_frac(beat)?;
            Some(Tempo {
                beat,
                bpm: bpm.trim().parse().ok()?,
            })
        }
        None => Some(Tempo {
            beat: unit,
            bpm: rest.parse().ok()?,
        }),
    }
}

fn parse_key(s: &str) -> Result<Key, String> {
    let mut words = s.split_whitespace();
    let Some(first) = words.next() else {
        return Ok(Key {
            tonic: Step::C,
            alter: 0,
            mode: Mode::Major,
        });
    };
    for w in words {
        if !w.contains('=') {
            return Err(format!("unsupported key modifier `{w}`"));
        }
    }
    if first.eq_ignore_ascii_case("none") {
        return Ok(Key {
            tonic: Step::C,
            alter: 0,
            mode: Mode::Major,
        });
    }
    let mut chars = first.chars();
    let tonic = chars
        .next()
        .filter(|c| c.is_ascii_uppercase())
        .and_then(Step::from_letter)
        .ok_or_else(|| format!("unsupported key `{first}`"))?;
    let rest: String = chars.collect();
    let (alter, mode_str) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest.as_str()),
    };
    let m = mode_str.to_ascii_lowercase();
    let mode = match m.as_str() {
        "" => Mode::Major,
        "m" => Mode::Minor,
        _ => match m.get(..3) {
            Some("maj") => Mode::Major,
            Some("min") => Mode::Minor,
            Some("ion") => Mode::Ionian,
            Some("dor") => Mode::Dorian,
            Some("phr") => Mode::Phrygian,
            Some("lyd") => Mode::Lydian,
            Some("mix") => Mode::Mixolydian,
            Some("aeo") => Mode::Aeolian,
            Some("loc") => Mode::Locrian,
            _ => return Err(format!("unsupported mode `{mode_str}`")),
        },
    };
    Ok(Key { tonic, alter, mode })
}

/// `key="value"` (or `key=value`) from a field's attribute list.
fn attr(value: &str, key: &str) -> Option<String> {
    let padded = format!(" {value}");
    let at = padded.find(&format!(" {key}="))?;
    let rest = &padded[at + key.len() + 2..];
    let v = match rest.strip_prefix('"') {
        Some(q) => q.split('"').next().unwrap_or(""),
        None => rest.split_whitespace().next().unwrap_or(""),
    };
    Some(v.to_string())
}
