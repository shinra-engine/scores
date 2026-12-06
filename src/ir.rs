//! Score IR: the format-neutral tree every front end parses into and every
//! back end emits from. Pitches are absolute (key signature and measure
//! accidentals already applied); durations are exact fractions of a whole note.

use serde::{Deserialize, Serialize};

/// Derive the TypeScript type and the wasm ABI only when building for JS.
macro_rules! ir_type {
    ($($item:item)*) => {$(
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
        $item
    )*};
}

ir_type! {
    /// Exact rational number, always stored reduced with `den > 0`.
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub struct Frac {
        pub num: u32,
        pub den: u32,
    }

    /// Half-open range into the source text, in UTF-16 code units so that
    /// `src.slice(start, end)` works directly in JavaScript.
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub struct Span {
        pub start: u32,
        pub end: u32,
    }

    #[derive(Copy, Eq, Hash)]
    pub enum Step { C, D, E, F, G, A, B }

    /// Spelled pitch. `octave` follows scientific pitch notation (C4 = middle C).
    #[serde(rename_all = "camelCase")]
    pub struct Pitch {
        pub step: Step,
        pub alter: i8,
        pub octave: i8,
    }

    #[serde(rename_all = "lowercase")]
    #[derive(Copy, Eq, Hash)]
    pub enum Mode { Major, Minor, Ionian, Dorian, Phrygian, Lydian, Mixolydian, Aeolian, Locrian }

    #[serde(rename_all = "camelCase")]
    pub struct Key {
        pub tonic: Step,
        pub alter: i8,
        pub mode: Mode,
    }

    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub struct Meter {
        pub num: u32,
        pub den: u32,
    }

    /// `beats` per minute, where one beat lasts `beat` of a whole note.
    #[serde(rename_all = "camelCase")]
    pub struct Tempo {
        pub beat: Frac,
        pub bpm: u32,
    }

    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub enum BarKind { Single, Double, End, Start, RepeatStart, RepeatEnd, RepeatBoth }

    #[serde(tag = "kind", rename_all = "camelCase")]
    pub enum Event {
        #[serde(rename_all = "camelCase")]
        Note { pitch: Pitch, dur: Frac, tie: bool, span: Span },
        #[serde(rename_all = "camelCase")]
        Chord { pitches: Vec<Pitch>, dur: Frac, tie: bool, span: Span },
        #[serde(rename_all = "camelCase")]
        Rest { dur: Frac, span: Span },
        #[serde(rename_all = "camelCase")]
        Bar { bar: BarKind, span: Span },
    }

    #[serde(rename_all = "camelCase")]
    pub struct Score {
        pub title: Option<String>,
        pub meter: Meter,
        pub key: Key,
        pub tempo: Option<Tempo>,
        pub events: Vec<Event>,
    }

    /// A front-end error with the source range it points at.
    #[serde(rename_all = "camelCase")]
    pub struct ParseError {
        pub message: String,
        pub span: Span,
    }
}

impl Frac {
    pub fn new(num: u32, den: u32) -> Self {
        assert!(den != 0, "zero denominator");
        let g = gcd(num, den).max(1);
        Frac {
            num: num / g,
            den: den / g,
        }
    }
}

impl std::ops::Mul for Frac {
    type Output = Frac;
    fn mul(self, o: Frac) -> Frac {
        Frac::new(self.num * o.num, self.den * o.den)
    }
}

impl std::ops::Div for Frac {
    type Output = Frac;
    fn div(self, o: Frac) -> Frac {
        Frac::new(self.num * o.den, self.den * o.num)
    }
}

impl std::ops::Add for Frac {
    type Output = Frac;
    fn add(self, o: Frac) -> Frac {
        Frac::new(self.num * o.den + o.num * self.den, self.den * o.den)
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

impl Step {
    pub const ALL: [Step; 7] = [
        Step::C,
        Step::D,
        Step::E,
        Step::F,
        Step::G,
        Step::A,
        Step::B,
    ];

    /// Semitones above C.
    pub fn semitone(self) -> i32 {
        [0, 2, 4, 5, 7, 9, 11][self as usize]
    }
    /// Position on the circle of fifths for the natural note (F = -1 … B = 5).
    pub fn fifths(self) -> i32 {
        [0, 2, 4, -1, 1, 3, 5][self as usize]
    }
    pub fn letter(self) -> char {
        "CDEFGAB".as_bytes()[self as usize] as char
    }
    pub fn from_letter(c: char) -> Option<Step> {
        "CDEFGAB".find(c.to_ascii_uppercase()).map(|i| Step::ALL[i])
    }
}

impl Pitch {
    /// MIDI note number (C4 = 60, A4 = 69).
    pub fn midi(&self) -> i32 {
        (self.octave as i32 + 1) * 12 + self.step.semitone() + self.alter as i32
    }
}

impl Mode {
    /// Offset from the major key with the same tonic, in fifths.
    pub fn fifths_offset(self) -> i32 {
        match self {
            Mode::Major | Mode::Ionian => 0,
            Mode::Lydian => 1,
            Mode::Mixolydian => -1,
            Mode::Dorian => -2,
            Mode::Minor | Mode::Aeolian => -3,
            Mode::Phrygian => -4,
            Mode::Locrian => -5,
        }
    }
}

impl Key {
    /// Signed number of sharps (positive) or flats (negative).
    pub fn fifths(&self) -> i32 {
        self.tonic.fifths() + 7 * self.alter as i32 + self.mode.fifths_offset()
    }
    /// The alteration the key signature gives a step.
    pub fn alter_for(&self, step: Step) -> i8 {
        // Sharps are added in the order F C G D A E B; flats in reverse.
        let order = [
            Step::F,
            Step::C,
            Step::G,
            Step::D,
            Step::A,
            Step::E,
            Step::B,
        ];
        let n = self.fifths();
        let idx = order.iter().position(|s| *s == step).unwrap() as i32;
        let mut alter = 0;
        if n > 0 {
            alter += (n - idx + 6) / 7;
        } else if n < 0 {
            alter -= (-n - (6 - idx) + 6) / 7;
        }
        alter as i8
    }
}

impl Default for Score {
    fn default() -> Self {
        Score {
            title: None,
            meter: Meter { num: 4, den: 4 },
            key: Key {
                tonic: Step::C,
                alter: 0,
                mode: Mode::Major,
            },
            tempo: None,
            events: Vec::new(),
        }
    }
}
