//! Harmony written on the music: chord symbols (`Cm/G`, `C-7`, `CΔ7`, `Cø`,
//! `C7(b9,#11)`, polychords `B#dim/C7`) and Roman numerals (`V65`, `V6/5`,
//! `V⁶₅`, `V7(65)`, `viio7/V`, `bVI`, `N6`, `Ger+65`). Each is parsed from the
//! many ways it is written into one tree ([`Harmony`]) and written back one
//! way ([`fmt::Display`]).

use std::fmt;

use crate::ir::*;

/// Parse the text of a chord symbol or annotation. Text that is neither a
/// chord nor a Roman numeral stays [`Harmony::Text`].
pub fn parse(text: &str, key: &Key) -> Harmony {
    let t = normalise(text);
    if let Some(numerals) = roman(&t, key) {
        return Harmony::Roman { numerals };
    }
    if let Some(h) = chord_or_poly(&t) {
        return h;
    }
    Harmony::Text {
        text: text.to_string(),
    }
}

/// One spelling for the symbols that have many: ♯ ♭ 𝄪 𝄫, raised and lowered
/// digits, dashes, full-width slashes, `6/9`, `of`.
fn normalise(text: &str) -> String {
    let mut s = String::new();
    for c in text.trim().chars() {
        match c {
            '♯' => s.push('#'),
            '♭' => s.push('b'),
            '𝄪' => s.push_str("##"),
            '𝄫' => s.push_str("bb"),
            '−' | '–' => s.push('-'),
            '／' => s.push('/'),
            '△' => s.push('Δ'),
            '⁰' | '₀' => s.push('0'),
            '¹' | '₁' => s.push('1'),
            '²' | '₂' => s.push('2'),
            '³' | '₃' => s.push('3'),
            '⁴' | '₄' => s.push('4'),
            '⁵' | '₅' => s.push('5'),
            '⁶' | '₆' => s.push('6'),
            '⁷' | '₇' => s.push('7'),
            '⁸' | '₈' => s.push('8'),
            '⁹' | '₉' => s.push('9'),
            '⁺' => s.push('+'),
            'Ø' => s.push('ø'),
            _ => s.push(c),
        }
    }
    s.replace("6/9", "69").replace(" of ", "/")
}

// ---------------------------------------------------------------- chord names

impl ChordName {
    /// The plain major triad on `root`, before any quality or tone is read.
    pub fn major(root: NoteName) -> Self {
        ChordName {
            root,
            triad: Triad::Major,
            sixth: false,
            seventh: None,
            extension: None,
            alterations: Vec::new(),
            added: Vec::new(),
            omitted: Vec::new(),
            altered: false,
            bass: None,
        }
    }
}

fn chord_or_poly(t: &str) -> Option<Harmony> {
    // A chord over a chord: `upper|lower`, `upper;lower` (two lines),
    // `upper over lower`, or `upper/lower` when lower is more than a note.
    for sep in ["|", ";", "\n", " over "] {
        if let Some((u, l)) = t.split_once(sep) {
            return Some(Harmony::Poly {
                upper: chord_name(u.trim())?,
                lower: chord_name(l.trim())?,
            });
        }
    }
    if let Some((u, l)) = t.split_once('/') {
        let mut upper = chord_name(u.trim())?;
        let l = l.trim();
        let chars: Vec<char> = l.chars().collect();
        let mut i = 0;
        if let Some(bass) = note_name(&chars, &mut i)
            && i == chars.len()
        {
            upper.bass = Some(bass);
            return Some(Harmony::Chord { chord: upper });
        }
        return Some(Harmony::Poly {
            upper,
            lower: chord_name(l)?,
        });
    }
    Some(Harmony::Chord {
        chord: chord_name(t)?,
    })
}

fn note_name(c: &[char], i: &mut usize) -> Option<NoteName> {
    let step = match c.get(*i)? {
        l @ 'A'..='G' => Step::from_letter(*l)?,
        _ => return None,
    };
    *i += 1;
    let mut alter = 0i8;
    while let Some(&a) = c.get(*i) {
        match a {
            '#' => alter += 1,
            'b' => alter -= 1,
            _ => break,
        }
        *i += 1;
        if alter.abs() == 2 {
            break;
        }
    }
    Some(NoteName { step, alter })
}

fn starts(c: &[char], i: usize, word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    c.len() >= i + w.len() && c[i..i + w.len()] == w[..]
}

fn number(c: &[char], i: &mut usize) -> Option<u8> {
    let start = *i;
    while c.get(*i).is_some_and(|d| d.is_ascii_digit()) {
        *i += 1;
    }
    c[start..*i].iter().collect::<String>().parse().ok()
}

/// A chord name with no slash: root, quality, sevenths, extensions,
/// alterations, added and omitted tones, in any of their usual spellings.
fn chord_name(t: &str) -> Option<ChordName> {
    let c: Vec<char> = t.chars().collect();
    let mut i = 0;
    let mut ch = ChordName::major(note_name(&c, &mut i)?);
    // A major seventh is asked for (maj, M, Δ) or the seventh is diminished (dim, °).
    let mut major = false;
    let mut delta = false;
    let mut dim = false;
    let mut first = true;
    let seventh = |major: bool, dim: bool| {
        if dim {
            Seventh::Diminished
        } else if major {
            Seventh::Major
        } else {
            Seventh::Minor
        }
    };
    while i < c.len() {
        let next_digit = c.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if matches!(c[i], '(' | ')' | ',' | ' ') {
            i += 1;
            continue;
        }
        if let Some(w) = ["maj", "Maj", "MAJ", "ma", "Ma"]
            .iter()
            .find(|w| starts(&c, i, w))
        {
            major = true;
            i += w.len();
        } else if c[i] == 'Δ' {
            major = true;
            delta = true;
            i += 1;
        } else if c[i] == 'M' && next_digit {
            major = true;
            i += 1;
        } else if let Some(w) = ["min", "mi", "m"].iter().find(|w| starts(&c, i, w)) {
            ch.triad = Triad::Minor;
            i += w.len();
        } else if c[i] == '-' && first {
            ch.triad = Triad::Minor;
            i += 1;
        } else if let Some(w) = ["omit", "no"].iter().find(|w| starts(&c, i, w)) {
            i += w.len();
            ch.omitted.push(number(&c, &mut i)?);
        } else if let Some(w) = ["dim", "°", "o"].iter().find(|w| starts(&c, i, w)) {
            ch.triad = Triad::Diminished;
            dim = true;
            i += w.chars().count();
        } else if c[i] == 'ø' {
            ch.triad = Triad::Diminished;
            ch.seventh = Some(Seventh::Minor);
            i += 1;
            if c.get(i) == Some(&'7') {
                i += 1;
            }
        } else if starts(&c, i, "aug") || (c[i] == '+' && (first || !next_digit)) {
            ch.triad = Triad::Augmented;
            i += if c[i] == '+' { 1 } else { 3 };
        } else if starts(&c, i, "sus") {
            i += 3;
            ch.triad = match number(&c, &mut i) {
                Some(2) => Triad::Sus2,
                Some(4) | None => Triad::Sus4,
                _ => return None,
            };
        } else if starts(&c, i, "add") {
            i += 3;
            let alter = accidental(&c, &mut i);
            ch.added.push(Tone {
                degree: number(&c, &mut i)?,
                alter,
            });
        } else if starts(&c, i, "alt") {
            ch.altered = true;
            ch.seventh.get_or_insert(Seventh::Minor);
            i += 3;
        } else if matches!(c[i], '#' | 'b' | '+' | '-') && next_digit {
            let alter = if matches!(c[i], '#' | '+') { 1 } else { -1 };
            i += 1;
            ch.alterations.push(Tone {
                degree: number(&c, &mut i)?,
                alter,
            });
        } else if c[i].is_ascii_digit() {
            match number(&c, &mut i)? {
                5 if first => ch.triad = Triad::Power,
                6 => ch.sixth = true,
                69 => {
                    ch.sixth = true;
                    ch.added.push(Tone {
                        degree: 9,
                        alter: 0,
                    });
                }
                7 => ch.seventh = Some(seventh(major, dim)),
                n @ (9 | 11 | 13) => {
                    ch.seventh = Some(seventh(major, dim));
                    ch.extension = Some(n);
                }
                2 => ch.added.push(Tone {
                    degree: 2,
                    alter: 0,
                }),
                4 => ch.triad = Triad::Sus4,
                _ => return None,
            }
        } else {
            return None;
        }
        first = false;
    }
    if delta && ch.seventh.is_none() {
        ch.seventh = Some(Seventh::Major);
    }
    // m7♭5 is the half-diminished chord: a diminished triad with a minor seventh.
    if ch.triad == Triad::Minor && ch.seventh == Some(Seventh::Minor) {
        let flat5 = Tone {
            degree: 5,
            alter: -1,
        };
        if let Some(k) = ch.alterations.iter().position(|t| *t == flat5) {
            ch.alterations.remove(k);
            ch.triad = Triad::Diminished;
        }
    }
    Some(ch)
}

fn accidental(c: &[char], i: &mut usize) -> i8 {
    match c.get(*i) {
        Some('#' | '+') => {
            *i += 1;
            1
        }
        Some('b' | '-') => {
            *i += 1;
            -1
        }
        _ => 0,
    }
}

// ------------------------------------------------------------- Roman numerals

/// A numeral before its root is spelled in a key.
struct Numeral {
    alter: i8,
    degree: u8,
    special: Option<Special>,
    upper: bool,
    quality: Option<RomanQuality>,
    seventh: bool,
    inversion: u8,
}

fn roman(t: &str, key: &Key) -> Option<Vec<RomanNumeral>> {
    // A slash between digits separates figures (`V6/5`); any other names the
    // key the chord before it is taken from (`V/V`).
    let c: Vec<char> = t.chars().collect();
    let mut parts = vec![String::new()];
    for (k, &ch) in c.iter().enumerate() {
        let digits =
            k > 0 && c[k - 1].is_ascii_digit() && c.get(k + 1).is_some_and(|d| d.is_ascii_digit());
        if ch == '/' && !digits {
            parts.push(String::new());
        } else if !matches!(ch, '/' | ' ' | '_' | '^' | ',' | '(' | ')') {
            parts.last_mut()?.push(ch);
        }
    }
    let numerals: Vec<Numeral> = parts
        .iter()
        .map(String::as_str)
        .map(numeral)
        .collect::<Option<_>>()?;

    // Spell right to left: each numeral's root is the tonic for the one before it.
    let mut tonic = NoteName {
        step: key.tonic,
        alter: key.alter,
    };
    let mut mode = key.mode;
    let mut out: Vec<RomanNumeral> = Vec::with_capacity(numerals.len());
    for n in numerals.into_iter().rev() {
        let root = spell(tonic, mode, &n);
        tonic = root;
        mode = if n.upper { Mode::Major } else { Mode::Minor };
        out.push(RomanNumeral {
            alter: n.alter,
            degree: n.degree,
            special: n.special,
            upper: n.upper,
            quality: n.quality,
            seventh: n.seventh,
            inversion: n.inversion,
            root,
        });
    }
    out.reverse();
    Some(out)
}

fn numeral(p: &str) -> Option<Numeral> {
    let c: Vec<char> = p.chars().collect();
    let mut i = 0;
    let alter = match c.first()? {
        '#' => 1,
        'b' => -1,
        _ => 0,
    };
    if alter != 0 {
        i += 1;
    }
    let (special, degree, upper) = if let Some((w, s)) = [
        ("Ger", Special::German),
        ("It", Special::Italian),
        ("Fr", Special::French),
        ("N", Special::Neapolitan),
    ]
    .iter()
    .find(|(w, _)| starts(&c, i, w))
    {
        i += w.len();
        let degree = if *s == Special::Neapolitan { 2 } else { 6 };
        (Some(*s), degree, true)
    } else {
        let start = i;
        while c.get(i).is_some_and(|l| "IViv".contains(*l)) {
            i += 1;
        }
        let run: String = c[start..i].iter().collect();
        let upper = run.chars().all(|l| l.is_ascii_uppercase());
        if !upper && !run.chars().all(|l| l.is_ascii_lowercase()) {
            return None;
        }
        let degree = ["I", "II", "III", "IV", "V", "VI", "VII"]
            .iter()
            .position(|n| *n == run.to_ascii_uppercase())? as u8
            + 1;
        (None, degree, upper)
    };

    let mut quality = None;
    let mut seventh = false;
    if let Some(w) = ["maj", "Δ", "M"].iter().find(|w| starts(&c, i, w)) {
        quality = Some(RomanQuality::MajorSeventh);
        seventh = true;
        i += w.chars().count();
    } else {
        match c.get(i) {
            Some('°' | 'o') => quality = Some(RomanQuality::Diminished),
            Some('ø') => {
                quality = Some(RomanQuality::HalfDiminished);
                seventh = true;
            }
            Some('+') => quality = Some(RomanQuality::Augmented),
            _ => {}
        }
        if quality.is_some() {
            i += 1;
        }
    }

    let figures: String = c[i..].iter().collect();
    if !figures.chars().all(|d| d.is_ascii_digit()) {
        return None;
    }
    let (sev, inversion) = if figures.is_empty() {
        match special {
            Some(Special::Neapolitan | Special::Italian) => (false, 1),
            Some(Special::French) => (true, 2),
            Some(Special::German) => (true, 1),
            None => (seventh, 0),
        }
    } else {
        figured(&figures)?
    };
    if special.is_some() {
        quality = None;
    }
    Some(Numeral {
        alter,
        degree,
        special,
        upper,
        quality,
        seventh: seventh || sev,
        inversion,
    })
}

/// Figured-bass figures: whether there is a seventh, and the inversion.
fn figured(f: &str) -> Option<(bool, u8)> {
    Some(match f {
        "5" | "53" => (false, 0),
        "6" | "63" => (false, 1),
        "64" => (false, 2),
        "7" | "753" => (true, 0),
        "65" | "653" => (true, 1),
        "43" | "643" => (true, 2),
        "42" | "642" | "2" => (true, 3),
        // `V7(65)`: the seventh named, then its inversion.
        _ => {
            let rest = f.strip_prefix('7').filter(|r| !r.is_empty())?;
            let (s, inv) = figured(rest)?;
            (s || inv == 0, inv)
        }
    })
}

/// Semitones above the tonic of each degree of a mode.
fn scale(mode: Mode) -> [i32; 7] {
    const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    let r = match mode {
        Mode::Major | Mode::Ionian => 0,
        Mode::Dorian => 1,
        Mode::Phrygian => 2,
        Mode::Lydian => 3,
        Mode::Mixolydian => 4,
        Mode::Minor | Mode::Aeolian => 5,
        Mode::Locrian => 6,
    };
    std::array::from_fn(|d| (MAJOR[(d + r) % 7] - MAJOR[r]).rem_euclid(12))
}

fn spell(tonic: NoteName, mode: Mode, n: &Numeral) -> NoteName {
    let d = (n.degree - 1) as usize;
    let mut offset = match n.special {
        Some(Special::Neapolitan) => 1,
        Some(_) => 8,
        None => scale(mode)[d] + n.alter as i32,
    };
    // In minor, vii° is built on the raised seventh, the leading tone.
    if n.special.is_none() && d == 6 && !n.upper && scale(mode)[6] == 10 && n.alter == 0 {
        offset += 1;
    }
    let tonic_index = Step::ALL.iter().position(|s| *s == tonic.step).unwrap_or(0);
    let step = Step::ALL[(tonic_index + d) % 7];
    let target = tonic.step.semitone() + tonic.alter as i32 + offset;
    let mut alter = (target - step.semitone()).rem_euclid(12);
    if alter > 6 {
        alter -= 12;
    }
    NoteName {
        step,
        alter: alter as i8,
    }
}

// ------------------------------------------------------------------- writing

fn accidentals(f: &mut fmt::Formatter, alter: i8) -> fmt::Result {
    let c = if alter > 0 { "#" } else { "b" };
    for _ in 0..alter.unsigned_abs() {
        f.write_str(c)?;
    }
    Ok(())
}

impl fmt::Display for NoteName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.step.letter())?;
        accidentals(f, self.alter)
    }
}

impl fmt::Display for Tone {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        accidentals(f, self.alter)?;
        write!(f, "{}", self.degree)
    }
}

impl fmt::Display for ChordName {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.root)?;
        let n = self.extension.unwrap_or(7);
        match (self.triad, self.seventh) {
            (Triad::Diminished, Some(Seventh::Minor)) => write!(f, "m{n}b5")?,
            (Triad::Diminished, Some(_)) => write!(f, "dim{n}")?,
            (Triad::Diminished, None) => f.write_str("dim")?,
            (Triad::Minor, Some(Seventh::Major)) => write!(f, "m(maj{n})")?,
            (Triad::Minor, _) => f.write_str("m")?,
            (Triad::Augmented, _) => f.write_str("aug")?,
            (Triad::Power, _) => f.write_str("5")?,
            _ => {}
        }
        let nine = Tone {
            degree: 9,
            alter: 0,
        };
        let six_nine = self.sixth && self.added.contains(&nine);
        if self.sixth {
            f.write_str(if six_nine { "6/9" } else { "6" })?;
        }
        match (self.triad, self.seventh) {
            (Triad::Diminished, Some(_)) | (Triad::Minor, Some(Seventh::Major)) => {}
            (_, Some(Seventh::Major)) => write!(f, "maj{n}")?,
            (_, Some(_)) => write!(f, "{n}")?,
            _ => {}
        }
        match self.triad {
            Triad::Sus2 => f.write_str("sus2")?,
            Triad::Sus4 => f.write_str("sus4")?,
            _ => {}
        }
        for t in &self.alterations {
            write!(f, "{t}")?;
        }
        for t in self.added.iter().filter(|t| !(six_nine && **t == nine)) {
            write!(f, "add{t}")?;
        }
        for d in &self.omitted {
            write!(f, "no{d}")?;
        }
        if self.altered {
            f.write_str("alt")?;
        }
        if let Some(b) = self.bass {
            write!(f, "/{b}")?;
        }
        Ok(())
    }
}

/// Figured-bass figures for a seventh or triad in an inversion.
pub fn figures(seventh: bool, inversion: u8) -> &'static str {
    match (seventh, inversion) {
        (false, 1) => "6",
        (false, 2) => "64",
        (true, 0) => "7",
        (true, 1) => "65",
        (true, 2) => "43",
        (true, _) => "42",
        _ => "",
    }
}

impl fmt::Display for RomanNumeral {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        accidentals(f, self.alter)?;
        if let Some(s) = self.special {
            let name = match s {
                Special::Neapolitan => "N",
                Special::Italian => "It",
                Special::French => "Fr",
                Special::German => "Ger",
            };
            return write!(f, "{name}{}", figures(self.seventh, self.inversion));
        }
        let n = ["I", "II", "III", "IV", "V", "VI", "VII"][(self.degree - 1) as usize];
        if self.upper {
            f.write_str(n)?;
        } else {
            f.write_str(&n.to_ascii_lowercase())?;
        }
        let fig = figures(self.seventh, self.inversion);
        match self.quality {
            Some(RomanQuality::Diminished) => f.write_str("o")?,
            Some(RomanQuality::HalfDiminished) => f.write_str("ø")?,
            Some(RomanQuality::Augmented) => f.write_str("+")?,
            // `IM7`, `IM65`: the M stands before the figures.
            Some(RomanQuality::MajorSeventh) => f.write_str("M")?,
            None => {}
        }
        f.write_str(fig)
    }
}

impl fmt::Display for Harmony {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Harmony::Chord { chord } => write!(f, "{chord}"),
            Harmony::Poly { upper, lower } => {
                // `D/C` would read as a bass note: a bare lower triad needs `|`.
                let bare = *lower == ChordName::major(lower.root);
                write!(f, "{upper}{}{lower}", if bare { "|" } else { "/" })
            }
            Harmony::Roman { numerals } => {
                for (k, n) in numerals.iter().enumerate() {
                    if k > 0 {
                        f.write_str("/")?;
                    }
                    write!(f, "{n}")?;
                }
                Ok(())
            }
            Harmony::Text { text } => f.write_str(text),
        }
    }
}

/// The mark as ABC: the text in quotes, after its placement sign.
pub fn quoted(m: &HarmonyMark) -> String {
    let place = match m.place {
        Place::Chord => "",
        Place::Above => "^",
        Place::Below => "_",
        Place::Left => "<",
        Place::Right => ">",
        Place::Free => "@",
    };
    format!("\"{place}{}\"", m.harmony)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(tonic: Step, alter: i8, mode: Mode) -> Key {
        Key { tonic, alter, mode }
    }
    const C: Key = Key {
        tonic: Step::C,
        alter: 0,
        mode: Mode::Major,
    };

    fn canon(t: &str) -> String {
        parse(t, &C).to_string()
    }

    #[test]
    fn chord_spellings_meet_in_one_tree() {
        for (a, b) in [
            ("Cm", "C-"),
            ("Cm", "Cmin"),
            ("Cm7", "C-7"),
            ("Cmaj7", "CΔ7"),
            ("Cmaj7", "CΔ"),
            ("Cmaj7", "CM7"),
            ("Cmaj7", "C△7"),
            ("Cm7b5", "Cø"),
            ("Cm7b5", "Cø7"),
            ("Cm7b5", "C-7♭5"),
            ("Cdim7", "C°7"),
            ("Cdim7", "Co7"),
            ("Caug", "C+"),
            ("C7#9", "C7(#9)"),
            ("C7b9#11", "C7(b9,#11)"),
            ("C6/9", "C69"),
            ("Cm(maj7)", "CmM7"),
            ("Cm(maj7)", "C-Δ7"),
            ("C7sus4", "C7sus"),
            ("F#m7", "F♯m7"),
            ("Bbmaj9", "B♭Δ9"),
        ] {
            assert_eq!(parse(a, &C), parse(b, &C), "{a} = {b}");
        }
        assert_eq!(canon("C-7♭5"), "Cm7b5");
        assert_eq!(canon("CΔ"), "Cmaj7");
        assert_eq!(canon("C7(b9,#11)"), "C7b9#11");
    }

    #[test]
    fn slash_is_a_bass_note_or_a_lower_chord() {
        let Harmony::Chord { chord } = parse("Cm/G", &C) else {
            panic!("slash chord")
        };
        assert_eq!(chord.bass.map(|b| b.to_string()), Some("G".into()));
        assert_eq!(chord.triad, Triad::Minor);

        let Harmony::Poly { upper, lower } = parse("B#dim/C7", &C) else {
            panic!("polychord")
        };
        assert_eq!(upper.to_string(), "B#dim");
        assert_eq!(lower.to_string(), "C7");
        assert_eq!(parse("B#dim|C7", &C), parse("B#dim/C7", &C));
        assert_eq!(parse("B♯dim over C7", &C), parse("B#dim/C7", &C));
        // A bare lower triad is written with `|`, so it reads back the same.
        let d_over_c = parse("D|C", &C);
        assert_eq!(d_over_c.to_string(), "D|C");
        assert_eq!(parse(&d_over_c.to_string(), &C), d_over_c);
    }

    fn numerals(t: &str, k: &Key) -> Vec<RomanNumeral> {
        match parse(t, k) {
            Harmony::Roman { numerals } => numerals,
            h => panic!("{t} is not a numeral: {h:?}"),
        }
    }

    #[test]
    fn figures_meet_in_one_tree() {
        let g = key(Step::G, 0, Mode::Major);
        for t in ["V65", "V6/5", "V⁶₅", "V7(65)", "V7(6/5)", "V^6_5"] {
            let n = &numerals(t, &g)[0];
            assert!(n.seventh && n.inversion == 1, "{t}");
            assert_eq!(n.root.to_string(), "D", "{t}");
            assert_eq!(parse(t, &g).to_string(), "V65");
        }
        assert_eq!(parse("I6/4", &g).to_string(), "I64");
        assert_eq!(parse("V2", &g).to_string(), "V42");
    }

    #[test]
    fn numerals_are_spelled_in_their_key() {
        let a_minor = key(Step::A, 0, Mode::Minor);
        let root = |t: &str, k: &Key| numerals(t, k)[0].root.to_string();
        assert_eq!(root("vii°7", &a_minor), "G#");
        assert_eq!(root("VII", &a_minor), "G");
        assert_eq!(root("III", &a_minor), "C");
        assert_eq!(root("V7/V", &C), "D");
        assert_eq!(root("viio7/ii", &C), "C#");
        assert_eq!(root("bVI", &C), "Ab");
        assert_eq!(root("N6", &C), "Db");
        assert_eq!(root("Ger+65", &C), "Ab");
        assert_eq!(root("V", &key(Step::E, -1, Mode::Major)), "Bb");
        assert_eq!(parse("viiø7", &C).to_string(), "viiø7");
        assert_eq!(parse("It+6", &C).to_string(), "It6");
    }

    #[test]
    fn other_text_stays_text() {
        for t in ["Allegro", "rit.", "Fine", "via", "Hello"] {
            assert!(matches!(parse(t, &C), Harmony::Text { .. }), "{t}");
        }
    }
}
