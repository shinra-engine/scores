//! MusicXML 4.0 (score-partwise) writer <https://www.w3.org/2021/06/musicxml40/>.
//!
//! Written only: a score goes out to MuseScore, Dorico, Finale and the like.
//! What is written on the music goes out as what it was read as, spelled as
//! the author wrote it (keeping one spelling is the author's to do):
//! - chord symbols and polychords as `<harmony>`: root, kind, bass and
//!   degrees for the reader to play and transpose, the author's text in
//!   `text` attributes for it to show;
//! - Roman numerals as `<harmony>` numerals, the way MuseScore's Roman
//!   numeral analysis reads them: the figures stacked (`V65`: V, then 6
//!   above 5);
//! - other text as `<words>`.
//!
//! Pitches are written as they sound: an octave clef (`clef-octave-change`)
//! shows guitars and basses an octave up. Drums are unpitched notes at their
//! drum-kit places, one `<score-instrument>` per sound.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::abc::clef;
use crate::drums;
use crate::gm;
use crate::ir::*;

/// The score as a MusicXML document.
pub fn emit(score: &Score) -> String {
    let div = divisions(score);
    let mut out = String::new();
    out.push_str(concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n",
        "<!DOCTYPE score-partwise PUBLIC \"-//Recordare//DTD MusicXML 4.0 Partwise//EN\" ",
        "\"http://www.musicxml.org/dtds/partwise.dtd\">\n",
        "<score-partwise version=\"4.0\">\n",
    ));
    if let Some(t) = &score.title {
        let _ = writeln!(
            out,
            "  <work>\n    <work-title>{}</work-title>\n  </work>",
            esc(t)
        );
    }
    let _ = writeln!(
        out,
        "  <identification>\n    <encoding>\n      <software>scores {}</software>\n    </encoding>\n  </identification>",
        crate::VERSION
    );

    out.push_str("  <part-list>\n");
    let mut channel = 0;
    for (n, part) in score.parts.iter().enumerate() {
        let id = part_id(n);
        let _ = writeln!(out, "    <score-part id=\"{id}\">");
        let _ = writeln!(
            out,
            "      <part-name>{}</part-name>",
            esc(&part_name(part))
        );
        if part.instrument.percussion {
            for key in drum_keys(part) {
                let name = drums::name(key).map_or_else(|| format!("Drum {key}"), str::to_string);
                let _ = writeln!(
                    out,
                    "      <score-instrument id=\"{id}-I{key}\">\n        <instrument-name>{}</instrument-name>\n      </score-instrument>",
                    esc(&name)
                );
            }
            for key in drum_keys(part) {
                let _ = writeln!(
                    out,
                    "      <midi-instrument id=\"{id}-I{key}\">\n        <midi-channel>10</midi-channel>\n        <midi-unpitched>{}</midi-unpitched>\n      </midi-instrument>",
                    key as u32 + 1
                );
            }
        } else {
            // Channels 1–16 in turn, leaving 10 to the drums.
            channel = channel % 16 + 1;
            if channel == 10 {
                channel = 11;
            }
            let _ = writeln!(
                out,
                "      <score-instrument id=\"{id}-I1\">\n        <instrument-name>{}</instrument-name>\n      </score-instrument>",
                esc(&part_name(part))
            );
            let _ = writeln!(
                out,
                "      <midi-instrument id=\"{id}-I1\">\n        <midi-channel>{channel}</midi-channel>\n        <midi-program>{}</midi-program>\n      </midi-instrument>",
                part.instrument.program as u32 + 1
            );
        }
        out.push_str("    </score-part>\n");
    }
    out.push_str("  </part-list>\n");

    for (n, part) in score.parts.iter().enumerate() {
        write_part(&mut out, score, n, part, div);
    }
    out.push_str("</score-partwise>\n");
    out
}

fn part_id(n: usize) -> String {
    format!("P{}", n + 1)
}

fn part_name(part: &Part) -> String {
    match &part.name {
        Some(n) => n.clone(),
        None if part.instrument.percussion => "Drums".into(),
        None => gm::name(part.instrument.program).into(),
    }
}

fn pitches(e: &Event) -> &[Pitch] {
    match e {
        Event::Note { pitch, .. } => std::slice::from_ref(pitch),
        Event::Chord { pitches, .. } => pitches,
        _ => &[],
    }
}

/// Every GM drum key a drum part plays.
fn drum_keys(part: &Part) -> BTreeSet<u8> {
    part.voices
        .iter()
        .flat_map(|v| &v.events)
        .flat_map(pitches)
        .filter_map(|p| u8::try_from(p.midi()).ok())
        .collect()
}

// ------------------------------------------------------------------ durations

fn sub(a: Frac, b: Frac) -> Frac {
    Frac::new(a.num * b.den - b.num * a.den, a.den * b.den)
}

fn le(a: Frac, b: Frac) -> bool {
    (a.num as u64) * (b.den as u64) <= (b.num as u64) * (a.den as u64)
}

const TYPES: [&str; 9] = [
    "breve", "whole", "half", "quarter", "eighth", "16th", "32nd", "64th", "128th",
];

/// A length one note symbol shows: its type and dots.
#[derive(Clone, Copy)]
struct Symbol {
    len: Frac,
    kind: Option<&'static str>,
    dots: u8,
}

/// Split a length into note symbols, longest first; the pieces are tied. A
/// length off the power-of-two grid (no tuplets yet) stays one piece, typeless.
fn symbols(len: Frac) -> Vec<Symbol> {
    if len.num == 0 {
        return Vec::new();
    }
    if !len.den.is_power_of_two() {
        return vec![Symbol {
            len,
            kind: None,
            dots: 0,
        }];
    }
    // Every symbol from a double-dotted breve down to a 128th, longest first.
    let mut all = Vec::new();
    for (j, kind) in TYPES.iter().enumerate() {
        // breve = 2/1, whole = 1/1, half = 1/2 …
        let base = if j == 0 {
            Frac::new(2, 1)
        } else {
            Frac::new(1, 1 << (j - 1))
        };
        for (dots, (n, d)) in [(2u8, (7, 4)), (1, (3, 2)), (0, (1, 1))] {
            all.push(Symbol {
                len: base * Frac::new(n, d),
                kind: Some(kind),
                dots,
            });
        }
    }
    let mut out = Vec::new();
    let mut rest = len;
    while rest.num > 0 {
        match all.iter().find(|s| le(s.len, rest)) {
            Some(s) => {
                out.push(*s);
                rest = sub(rest, s.len);
            }
            None => {
                out.push(Symbol {
                    len: rest,
                    kind: None,
                    dots: 0,
                });
                break;
            }
        }
    }
    out
}

/// Divisions per quarter note: every piece of every event a whole number.
fn divisions(score: &Score) -> u32 {
    let mut div = 1u32;
    for e in score
        .parts
        .iter()
        .flat_map(|p| &p.voices)
        .flat_map(|v| &v.events)
    {
        let dur = match e {
            Event::Note { dur, .. } | Event::Chord { dur, .. } | Event::Rest { dur, .. } => *dur,
            Event::Bar { .. } => continue,
        };
        for s in symbols(dur) {
            // In quarters: 4·num/den, whole once times den / gcd(4·num, den).
            let q = Frac::new(4 * s.len.num, s.len.den);
            div = lcm(div, q.den);
        }
    }
    div
}

fn lcm(a: u32, b: u32) -> u32 {
    let mut x = a;
    let mut y = b;
    while y != 0 {
        (x, y) = (y, x % y);
    }
    a / x * b
}

fn ticks(len: Frac, div: u32) -> u32 {
    len.num * 4 * div / len.den
}

// ------------------------------------------------------------------- measures

/// One voice's share of a measure: its events, and the bar lines around it.
#[derive(Default)]
struct Measure {
    events: Vec<usize>,
    left: Option<BarKind>,
    right: Option<BarKind>,
}

/// Cut a voice into measures at its bar lines. A repeat sign that opens a
/// section stands on the left of the measure it opens.
fn measures(voice: &Voice) -> Vec<Measure> {
    let mut out: Vec<Measure> = Vec::new();
    let mut cur = Measure::default();
    for (i, e) in voice.events.iter().enumerate() {
        let Event::Bar { bar, .. } = e else {
            cur.events.push(i);
            continue;
        };
        let bar = *bar;
        if cur.events.is_empty() {
            // A bar line before any note: it closes the measure before, or
            // opens this one.
            match (bar, out.last_mut()) {
                (BarKind::RepeatStart | BarKind::Start, _) | (_, None) => cur.left = Some(bar),
                (BarKind::RepeatBoth, Some(prev)) => {
                    prev.right = Some(BarKind::RepeatEnd);
                    cur.left = Some(BarKind::RepeatStart);
                }
                (_, Some(prev)) => prev.right = Some(bar),
            }
            continue;
        }
        let next_left = match bar {
            BarKind::RepeatStart | BarKind::RepeatBoth => Some(BarKind::RepeatStart),
            _ => None,
        };
        cur.right = Some(match bar {
            BarKind::RepeatStart => BarKind::Single,
            BarKind::RepeatBoth => BarKind::RepeatEnd,
            b => b,
        });
        out.push(std::mem::take(&mut cur));
        cur.left = next_left;
    }
    if !cur.events.is_empty() {
        out.push(cur);
    }
    out
}

fn barline(out: &mut String, location: &str, bar: BarKind) {
    let (style, repeat) = match bar {
        BarKind::Single => return,
        BarKind::Double => ("light-light", None),
        BarKind::End => ("light-heavy", None),
        BarKind::Start => ("heavy-light", None),
        BarKind::RepeatStart => ("heavy-light", Some("forward")),
        BarKind::RepeatEnd | BarKind::RepeatBoth => ("light-heavy", Some("backward")),
    };
    let _ = write!(
        out,
        "      <barline location=\"{location}\">\n        <bar-style>{style}</bar-style>\n"
    );
    if let Some(d) = repeat {
        let _ = writeln!(out, "        <repeat direction=\"{d}\"/>");
    }
    out.push_str("      </barline>\n");
}

// ----------------------------------------------------------------------- parts

fn write_part(out: &mut String, score: &Score, n: usize, part: &Part, div: u32) {
    let id = part_id(n);
    let _ = writeln!(out, "  <part id=\"{id}\">");
    let voices: Vec<Vec<Measure>> = part.voices.iter().map(measures).collect();
    let count = voices.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let drums = part.instrument.percussion;

    for m in 0..count {
        let _ = writeln!(out, "    <measure number=\"{}\">", m + 1);
        if let Some(left) = voices.iter().find_map(|v| v.get(m).and_then(|x| x.left)) {
            barline(out, "left", left);
        }
        if m == 0 {
            attributes(out, score, part, div);
            if n == 0 {
                tempo(out, score);
            }
        }
        let mut right = None;
        let filled: Vec<usize> = (0..voices.len())
            .filter(|&v| voices[v].get(m).is_some())
            .collect();
        for (k, &v) in filled.iter().enumerate() {
            let measure = &voices[v][m];
            right = right.or(measure.right);
            let mut length = 0;
            for &i in &measure.events {
                let voice = &part.voices[v];
                for mark in voice.harmony.iter().filter(|h| h.event as usize == i) {
                    written(out, mark, &score.key, v + 1);
                }
                let tied_in = i > 0 && tie_of(&voice.events[i - 1]);
                length += event(out, &voice.events[i], tied_in, v + 1, &id, drums, div);
            }
            if k + 1 < filled.len() && length > 0 {
                let _ = writeln!(
                    out,
                    "      <backup>\n        <duration>{length}</duration>\n      </backup>"
                );
            }
        }
        if let Some(r) = right {
            barline(out, "right", r);
        }
        out.push_str("    </measure>\n");
    }
    out.push_str("  </part>\n");
}

fn tie_of(e: &Event) -> bool {
    matches!(
        e,
        Event::Note { tie: true, .. } | Event::Chord { tie: true, .. }
    )
}

fn attributes(out: &mut String, score: &Score, part: &Part, div: u32) {
    let mode = match score.key.mode {
        Mode::Major => "major",
        Mode::Minor => "minor",
        Mode::Ionian => "ionian",
        Mode::Dorian => "dorian",
        Mode::Phrygian => "phrygian",
        Mode::Lydian => "lydian",
        Mode::Mixolydian => "mixolydian",
        Mode::Aeolian => "aeolian",
        Mode::Locrian => "locrian",
    };
    let _ = write!(
        out,
        "      <attributes>\n        <divisions>{div}</divisions>\n        <key>\n          <fifths>{}</fifths>\n          <mode>{mode}</mode>\n        </key>\n        <time>\n          <beats>{}</beats>\n          <beat-type>{}</beat-type>\n        </time>\n",
        score.key.fifths(),
        score.meter.num,
        score.meter.den
    );
    let (sign, line, octave) = match clef(part).map(|(c, _)| c) {
        Some("perc") => ("percussion", None, 0),
        Some("treble-8") => ("G", Some(2), -1),
        Some("bass-8") => ("F", Some(4), -1),
        Some("bass") => ("F", Some(4), 0),
        _ => ("G", Some(2), 0),
    };
    let _ = writeln!(out, "        <clef>\n          <sign>{sign}</sign>");
    if let Some(l) = line {
        let _ = writeln!(out, "          <line>{l}</line>");
    }
    if octave != 0 {
        let _ = writeln!(
            out,
            "          <clef-octave-change>{octave}</clef-octave-change>"
        );
    }
    out.push_str("        </clef>\n      </attributes>\n");
}

fn tempo(out: &mut String, score: &Score) {
    let Some(t) = &score.tempo else { return };
    let quarters = t.bpm as f64 * 4.0 * t.beat.num as f64 / t.beat.den as f64;
    out.push_str("      <direction placement=\"above\">\n");
    if let [
        Symbol {
            kind: Some(kind),
            dots,
            ..
        },
    ] = symbols(t.beat)[..]
    {
        let _ = writeln!(
            out,
            "        <direction-type>\n          <metronome>\n            <beat-unit>{kind}</beat-unit>"
        );
        for _ in 0..dots {
            out.push_str("            <beat-unit-dot/>\n");
        }
        let _ = writeln!(
            out,
            "            <per-minute>{}</per-minute>\n          </metronome>\n        </direction-type>",
            t.bpm
        );
    } else {
        out.push_str("        <direction-type>\n          <words/>\n        </direction-type>\n");
    }
    let _ = writeln!(
        out,
        "        <sound tempo=\"{quarters}\"/>\n      </direction>"
    );
}

/// A chord symbol, numeral or text, before the note it is on.
fn written(out: &mut String, mark: &HarmonyMark, key: &Key, voice: usize) {
    let placement = match mark.place {
        Place::Chord | Place::Above => " placement=\"above\"",
        Place::Below => " placement=\"below\"",
        Place::Left | Place::Right | Place::Free => "",
    };
    match &mark.harmony {
        Harmony::Chord { chord } => {
            let _ = writeln!(out, "      <harmony{placement}>");
            harmony_chord(out, chord, &mark.text);
            out.push_str("      </harmony>\n");
        }
        Harmony::Poly { upper, lower } => {
            let (u, l) = poly_halves(&mark.text);
            let _ = writeln!(out, "      <harmony{placement}>");
            harmony_chord(out, upper, u);
            harmony_chord(out, lower, l);
            out.push_str("      </harmony>\n");
        }
        Harmony::Roman { numerals } => {
            let _ = writeln!(out, "      <harmony{placement}>");
            roman(out, &numerals[0], &mark.text, key);
            out.push_str("      </harmony>\n");
        }
        Harmony::Text => words(out, &mark.text, placement, voice),
    }
}

fn words(out: &mut String, text: &str, placement: &str, voice: usize) {
    let _ = writeln!(
        out,
        "      <direction{placement}>\n        <direction-type>\n          <words>{}</words>\n        </direction-type>\n        <voice>{voice}</voice>\n      </direction>",
        esc(text)
    );
}

/// Where the numeral ends in the author's text: `bVII` `viiø43` `Ger65`
/// `V65/V` → (`bVII`, ``), (`vii`, `ø43`), (`Ger`, `65`), (`V`, `65/V`).
fn numeral_split(text: &str) -> (&str, &str) {
    let t = text.trim();
    let end: usize = t
        .chars()
        .take_while(|c| "#b♯♭".contains(*c))
        .map(char::len_utf8)
        .sum();
    let rest = &t[end..];
    let name = ["Ger", "It", "Fr", "N"]
        .iter()
        .find(|w| rest.starts_with(*w))
        .map_or_else(
            || {
                rest.chars()
                    .take_while(|c| "IViv".contains(*c))
                    .map(char::len_utf8)
                    .sum()
            },
            |w| w.len(),
        );
    t.split_at(end + name)
}

/// A Roman numeral as MuseScore's Roman numeral analysis reads it: the
/// numeral in `numeral-root`, the rest as written (quality, figures,
/// `/V`) in the kind's text, which it typesets with the figures stacked.
/// No `<inversion>`: the figures already say it, and a reader would add them
/// again.
fn roman(out: &mut String, n: &RomanNumeral, text: &str, key: &Key) {
    let (root, rest) = numeral_split(text);
    let _ = writeln!(
        out,
        "        <numeral>\n          <numeral-root text=\"{}\">{}</numeral-root>",
        esc(root),
        n.degree
    );
    if n.alter != 0 {
        let _ = writeln!(out, "          <numeral-alter>{}</numeral-alter>", n.alter);
    }
    let mode = if matches!(key.mode, Mode::Minor | Mode::Aeolian) {
        "minor"
    } else {
        "major"
    };
    let _ = writeln!(
        out,
        "          <numeral-key>\n            <numeral-fifths>{}</numeral-fifths>\n            <numeral-mode>{mode}</numeral-mode>\n          </numeral-key>\n        </numeral>",
        key.fifths()
    );
    let kind = match (n.special, n.quality, n.seventh, n.upper) {
        (Some(Special::Neapolitan), ..) => "Neapolitan",
        (Some(Special::Italian), ..) => "Italian",
        (Some(Special::French), ..) => "French",
        (Some(Special::German), ..) => "German",
        (None, Some(RomanQuality::HalfDiminished), ..) => "half-diminished",
        (None, Some(RomanQuality::Diminished), true, _) => "diminished-seventh",
        (None, Some(RomanQuality::Diminished), false, _) => "diminished",
        (None, Some(RomanQuality::Augmented), true, _) => "augmented-seventh",
        (None, Some(RomanQuality::Augmented), false, _) => "augmented",
        (None, Some(RomanQuality::MajorSeventh), _, true) => "major-seventh",
        (None, Some(RomanQuality::MajorSeventh), _, false) => "major-minor",
        (None, None, true, true) => "dominant",
        (None, None, true, false) => "minor-seventh",
        (None, None, false, true) => "major",
        (None, None, false, false) => "minor",
    };
    let _ = writeln!(out, "        <kind text=\"{}\">{kind}</kind>", esc(rest));
}

/// The author's text of each chord of a polychord: `B#dim/C7` → `B#dim`, `C7`.
fn poly_halves(text: &str) -> (&str, &str) {
    for sep in ["|", ";", "\n", " over "] {
        if let Some((u, l)) = text.split_once(sep) {
            return (u.trim(), l.trim());
        }
    }
    text.split_once('/')
        .map_or((text, ""), |(u, l)| (u.trim(), l.trim()))
}

/// What follows the root in the author's text, up to a slash bass:
/// `D7/F#` → `7`, `C-7` → `-7`.
fn kind_text<'a>(text: &'a str, chord: &ChordName) -> &'a str {
    let mut rest = text.trim();
    let mut chars = rest.char_indices();
    chars.next();
    let after = chars
        .find(|&(_, c)| !"#b♯♭𝄪𝄫".contains(c))
        .map_or(rest.len(), |(i, _)| i);
    rest = &rest[after..];
    if chord.bass.is_some()
        && let Some(slash) = rest.rfind('/')
    {
        rest = &rest[..slash];
    }
    rest
}

/// The MusicXML kind of a chord, with the tones its kind does not name.
fn kind(c: &ChordName) -> &'static str {
    let ext = c.extension.unwrap_or(7);
    match (c.triad, c.seventh) {
        (Triad::Major, None) if c.sixth => "major-sixth",
        (Triad::Major, None) => "major",
        (Triad::Major, Some(Seventh::Major)) => match ext {
            9 => "major-ninth",
            11 => "major-11th",
            13 => "major-13th",
            _ => "major-seventh",
        },
        (Triad::Major, Some(_)) => match ext {
            9 => "dominant-ninth",
            11 => "dominant-11th",
            13 => "dominant-13th",
            _ => "dominant",
        },
        (Triad::Minor, None) if c.sixth => "minor-sixth",
        (Triad::Minor, None) => "minor",
        (Triad::Minor, Some(Seventh::Major)) => "major-minor",
        (Triad::Minor, Some(_)) => match ext {
            9 => "minor-ninth",
            11 => "minor-11th",
            13 => "minor-13th",
            _ => "minor-seventh",
        },
        (Triad::Diminished, None) => "diminished",
        (Triad::Diminished, Some(Seventh::Minor)) => "half-diminished",
        (Triad::Diminished, Some(_)) => "diminished-seventh",
        (Triad::Augmented, None) => "augmented",
        (Triad::Augmented, Some(_)) => "augmented-seventh",
        (Triad::Sus2, _) => "suspended-second",
        (Triad::Sus4, _) => "suspended-fourth",
        (Triad::Power, _) => "power",
    }
}

/// One chord of a `<harmony>`: root, kind (shown as the author wrote it),
/// bass, and the tones added, altered or left out.
fn harmony_chord(out: &mut String, c: &ChordName, text: &str) {
    let _ = writeln!(
        out,
        "        <root>\n          <root-step>{}</root-step>",
        c.root.step.letter()
    );
    if c.root.alter != 0 {
        let _ = writeln!(out, "          <root-alter>{}</root-alter>", c.root.alter);
    }
    out.push_str("        </root>\n");
    let _ = writeln!(
        out,
        "        <kind text=\"{}\">{}</kind>",
        esc(kind_text(text, c)),
        kind(c)
    );
    if let Some(b) = c.bass {
        let _ = writeln!(
            out,
            "        <bass>\n          <bass-step>{}</bass-step>",
            b.step.letter()
        );
        if b.alter != 0 {
            let _ = writeln!(out, "          <bass-alter>{}</bass-alter>", b.alter);
        }
        out.push_str("        </bass>\n");
    }
    // The kind's text already shows these: they are for playing.
    let ext = c
        .extension
        .unwrap_or(if c.seventh.is_some() { 7 } else { 5 });
    let sixth_nine = c.sixth;
    let mut degree = |value: u8, alter: i8, kind: &str| {
        let _ = writeln!(
            out,
            "        <degree print-object=\"no\">\n          <degree-value>{value}</degree-value>\n          <degree-alter>{alter}</degree-alter>\n          <degree-type>{kind}</degree-type>\n        </degree>"
        );
    };
    for t in &c.alterations {
        let kind = if t.degree <= 5 || t.degree <= ext {
            "alter"
        } else {
            "add"
        };
        degree(t.degree, t.alter, kind);
    }
    for t in &c.added {
        if sixth_nine && t.degree == 9 && t.alter == 0 {
            degree(9, 0, "add");
            continue;
        }
        degree(t.degree, t.alter, "add");
    }
    for &d in &c.omitted {
        degree(d, 0, "subtract");
    }
}

/// Write one event; returns its length in divisions.
fn event(
    out: &mut String,
    e: &Event,
    tied_in: bool,
    voice: usize,
    part: &str,
    drums: bool,
    div: u32,
) -> u32 {
    let (dur, tie, notes): (Frac, bool, &[Pitch]) = match e {
        Event::Note {
            pitch, dur, tie, ..
        } => (*dur, *tie, std::slice::from_ref(pitch)),
        Event::Chord {
            pitches, dur, tie, ..
        } => (*dur, *tie, pitches),
        Event::Rest { dur, .. } => (*dur, false, &[]),
        Event::Bar { .. } => return 0,
    };
    let pieces = symbols(dur);
    let last = pieces.len().saturating_sub(1);
    let mut total = 0;
    for (k, s) in pieces.iter().enumerate() {
        let len = ticks(s.len, div);
        total += len;
        let stop = !notes.is_empty() && (k > 0 || tied_in);
        let start = !notes.is_empty() && (k < last || tie);
        if notes.is_empty() {
            note(
                out,
                None,
                false,
                len,
                *s,
                voice,
                (false, false),
                part,
                drums,
            );
        }
        for (j, p) in notes.iter().enumerate() {
            note(
                out,
                Some(p),
                j > 0,
                len,
                *s,
                voice,
                (stop, start),
                part,
                drums,
            );
        }
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn note(
    out: &mut String,
    pitch: Option<&Pitch>,
    chord: bool,
    len: u32,
    s: Symbol,
    voice: usize,
    (stop, start): (bool, bool),
    part: &str,
    drums: bool,
) {
    out.push_str("      <note>\n");
    if chord {
        out.push_str("        <chord/>\n");
    }
    let mut instrument = None;
    let mut head = None;
    match pitch {
        None => out.push_str("        <rest/>\n"),
        Some(p) if drums => {
            let key = u8::try_from(p.midi()).unwrap_or(0);
            let (step, octave) = match drums::written(key) {
                Some((written, h)) => {
                    head = h.map(|h| match h {
                        "harmonic" => "diamond",
                        h => h,
                    });
                    abc_place(written)
                }
                None => (p.step, p.octave),
            };
            instrument = Some(format!("{part}-I{key}"));
            let _ = writeln!(
                out,
                "        <unpitched>\n          <display-step>{}</display-step>\n          <display-octave>{octave}</display-octave>\n        </unpitched>",
                step.letter()
            );
        }
        Some(p) => {
            let _ = writeln!(
                out,
                "        <pitch>\n          <step>{}</step>",
                p.step.letter()
            );
            if p.alter != 0 {
                let _ = writeln!(out, "          <alter>{}</alter>", p.alter);
            }
            let _ = writeln!(
                out,
                "          <octave>{}</octave>\n        </pitch>",
                p.octave
            );
        }
    }
    let _ = writeln!(out, "        <duration>{len}</duration>");
    if stop {
        out.push_str("        <tie type=\"stop\"/>\n");
    }
    if start {
        out.push_str("        <tie type=\"start\"/>\n");
    }
    if let Some(id) = instrument {
        let _ = writeln!(out, "        <instrument id=\"{id}\"/>");
    }
    let _ = writeln!(out, "        <voice>{voice}</voice>");
    if let Some(kind) = s.kind {
        let _ = writeln!(out, "        <type>{kind}</type>");
    }
    for _ in 0..s.dots {
        out.push_str("        <dot/>\n");
    }
    if let Some(h) = head {
        let _ = writeln!(out, "        <notehead>{h}</notehead>");
    }
    if stop || start {
        out.push_str("        <notations>\n");
        if stop {
            out.push_str("          <tied type=\"stop\"/>\n");
        }
        if start {
            out.push_str("          <tied type=\"start\"/>\n");
        }
        out.push_str("        </notations>\n");
    }
    out.push_str("      </note>\n");
}

/// The staff place of an ABC note on the percussion clef: `^c'` → C6.
fn abc_place(note: &str) -> (Step, i8) {
    let mut step = Step::C;
    let mut octave = 4;
    for c in note.chars() {
        match c {
            'A'..='G' => step = Step::from_letter(c).unwrap_or(Step::C),
            'a'..='g' => {
                step = Step::from_letter(c).unwrap_or(Step::C);
                octave = 5;
            }
            '\'' => octave += 1,
            ',' => octave -= 1,
            _ => {}
        }
    }
    (step, octave)
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(len: Frac) -> Vec<(&'static str, u8)> {
        symbols(len)
            .iter()
            .map(|s| (s.kind.unwrap(), s.dots))
            .collect()
    }

    #[test]
    fn lengths_split_into_symbols() {
        assert_eq!(kinds(Frac::new(1, 4)), [("quarter", 0)]);
        assert_eq!(kinds(Frac::new(3, 8)), [("quarter", 1)]);
        assert_eq!(kinds(Frac::new(7, 16)), [("quarter", 2)]);
        assert_eq!(kinds(Frac::new(5, 8)), [("half", 0), ("eighth", 0)]);
        assert_eq!(kinds(Frac::new(2, 1)), [("breve", 0)]);
        assert!(symbols(Frac::new(1, 3))[0].kind.is_none());
    }

    #[test]
    fn repeats_stand_where_they_belong() {
        let n = || Event::Rest {
            dur: Frac::new(1, 4),
            span: Span { start: 0, end: 0 },
        };
        let b = |bar| Event::Bar {
            bar,
            span: Span { start: 0, end: 0 },
        };
        let v = Voice {
            events: vec![
                b(BarKind::RepeatStart),
                n(),
                b(BarKind::RepeatBoth),
                n(),
                b(BarKind::RepeatEnd),
            ],
            harmony: Vec::new(),
        };
        let m = measures(&v);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].left, Some(BarKind::RepeatStart));
        assert_eq!(m[0].right, Some(BarKind::RepeatEnd));
        assert_eq!(m[1].left, Some(BarKind::RepeatStart));
        assert_eq!(m[1].right, Some(BarKind::RepeatEnd));
    }
}
