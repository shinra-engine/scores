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

    /// General MIDI instrument: the one numbering ABC (`%%MIDI program`),
    /// MusicXML (`<midi-instrument>`), MIDI files and soundfonts all share.
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub struct Instrument {
        /// GM program 0–127 (0 = Acoustic Grand Piano).
        pub program: u8,
        /// MIDI channel 10: pitches are drum sounds, not notes.
        pub percussion: bool,
    }

    /// One line of events in time order.
    #[serde(rename_all = "camelCase")]
    #[derive(Default)]
    pub struct Voice {
        pub events: Vec<Event>,
        /// Chord symbols, Roman numerals and text written on the events.
        #[serde(default)]
        pub harmony: Vec<HarmonyMark>,
    }

    /// A note name without octave: a chord root or bass.
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub struct NoteName {
        pub step: Step,
        pub alter: i8,
    }

    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub enum Triad { Major, Minor, Diminished, Augmented, Sus2, Sus4, Power }

    /// The seventh above the root: minor (C7), major (Cmaj7), diminished (Cdim7).
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub enum Seventh { Minor, Major, Diminished }

    /// A chord tone by its degree above the root, raised or lowered: ♭9, ♯11.
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub struct Tone {
        pub degree: u8,
        pub alter: i8,
    }

    /// A chord symbol such as `Cm7b5/Gb`.
    #[serde(rename_all = "camelCase")]
    pub struct ChordName {
        pub root: NoteName,
        pub triad: Triad,
        /// An added sixth (C6, Cm6, C6/9).
        pub sixth: bool,
        pub seventh: Option<Seventh>,
        /// The highest stacked tone above the seventh: 9, 11 or 13.
        pub extension: Option<u8>,
        /// Raised or lowered tones: ♭5 ♯5 ♭9 ♯9 ♯11 ♭13.
        pub alterations: Vec<Tone>,
        /// Tones added without the ones between (add9).
        pub added: Vec<Tone>,
        /// Tones left out (no3, no5).
        pub omitted: Vec<u8>,
        /// `alt`: an altered dominant, tensions left to the player.
        pub altered: bool,
        /// The bass note of a slash chord.
        pub bass: Option<NoteName>,
    }

    /// Chromatic chords named for their country: N6, It+6, Fr+6, Ger+6.
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub enum Special { Neapolitan, Italian, French, German }

    /// The triad quality a Roman numeral's sign gives (the case gives major or minor).
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub enum RomanQuality { Diminished, HalfDiminished, Augmented, MajorSeventh }

    /// One Roman numeral, e.g. `♭VI`, `viiø7`, `V65`.
    #[serde(rename_all = "camelCase")]
    pub struct RomanNumeral {
        /// Raised or lowered from the scale degree (♭VI, ♯iv).
        pub alter: i8,
        /// Scale degree 1–7 of the root.
        pub degree: u8,
        pub special: Option<Special>,
        /// Written in capitals: a major triad (unless `quality` says otherwise).
        pub upper: bool,
        pub quality: Option<RomanQuality>,
        pub seventh: bool,
        /// 0 root position, 1 first (6 / 65), 2 second (64 / 43), 3 third (42).
        pub inversion: u8,
        /// The root, spelled in the key it belongs to.
        pub root: NoteName,
    }

    #[serde(tag = "kind", rename_all = "camelCase")]
    pub enum Harmony {
        Chord { chord: ChordName },
        /// A chord over a chord, drawn one above the other (upper structures).
        Poly { upper: ChordName, lower: ChordName },
        /// `numerals[0]` is the chord; each one after is the key it is taken
        /// from (`V7/V`: numerals = [V7, V]).
        Roman { numerals: Vec<RomanNumeral> },
        /// Any other text written on the music.
        Text,
    }

    /// Where the text is written: the chord-symbol line, or an ABC annotation
    /// (`"^…"` above, `"_…"` below, `"<…"` left, `">…"` right, `"@…"` free).
    #[serde(rename_all = "camelCase")]
    #[derive(Copy, Eq, Hash)]
    pub enum Place { Chord, Above, Below, Left, Right, Free }

    /// Harmony written on one event.
    #[serde(rename_all = "camelCase")]
    pub struct HarmonyMark {
        /// Index into the voice's events.
        pub event: u32,
        pub place: Place,
        /// The text as the author wrote it, without the quotes or the
        /// placement sign. Every writer gives it back as it is.
        pub text: String,
        /// What the text was read as: a chord, a Roman numeral or plain text.
        pub harmony: Harmony,
        /// The quoted text, quotes included.
        pub span: Span,
    }

    /// One instrument's staff (or staves) in the full score.
    #[serde(rename_all = "camelCase")]
    pub struct Part {
        pub id: String,
        pub name: Option<String>,
        pub instrument: Instrument,
        pub voices: Vec<Voice>,
    }

    /// The full score: every part shares the meter, key and tempo.
    #[serde(rename_all = "camelCase")]
    pub struct Score {
        pub title: Option<String>,
        pub meter: Meter,
        pub key: Key,
        pub tempo: Option<Tempo>,
        pub parts: Vec<Part>,
    }

    /// A sounding note on the playback timeline, in seconds. Tied notes are
    /// merged and repeats are expanded. `part`/`voice`/`event` index the IR.
    #[serde(rename_all = "camelCase")]
    pub struct ScheduledNote {
        pub part: u32,
        pub voice: u32,
        pub event: u32,
        pub midi: i32,
        pub start: f64,
        pub dur: f64,
        pub velocity: u8,
    }

    #[serde(rename_all = "camelCase")]
    pub struct Schedule {
        /// Sorted by start time.
        pub notes: Vec<ScheduledNote>,
        /// End of the last note, in seconds.
        pub duration: f64,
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
    /// Spell a MIDI note number, with sharps or flats.
    pub fn from_midi(midi: i32, flats: bool) -> Pitch {
        const SHARP: [(Step, i8); 12] = [
            (Step::C, 0),
            (Step::C, 1),
            (Step::D, 0),
            (Step::D, 1),
            (Step::E, 0),
            (Step::F, 0),
            (Step::F, 1),
            (Step::G, 0),
            (Step::G, 1),
            (Step::A, 0),
            (Step::A, 1),
            (Step::B, 0),
        ];
        const FLAT: [(Step, i8); 12] = [
            (Step::C, 0),
            (Step::D, -1),
            (Step::D, 0),
            (Step::E, -1),
            (Step::E, 0),
            (Step::F, 0),
            (Step::G, -1),
            (Step::G, 0),
            (Step::A, -1),
            (Step::A, 0),
            (Step::B, -1),
            (Step::B, 0),
        ];
        let pc = midi.rem_euclid(12) as usize;
        let (step, alter) = if flats { FLAT[pc] } else { SHARP[pc] };
        Pitch {
            step,
            alter,
            octave: (midi.div_euclid(12) - 1) as i8,
        }
    }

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

impl Key {
    /// Key from a signature (`fifths` sharps, negative = flats) and mode.
    pub fn from_fifths(fifths: i32, minor: bool) -> Key {
        let mode = if minor { Mode::Minor } else { Mode::Major };
        // Tonic of the major key on the circle of fifths, then shift for the mode.
        let t = fifths - mode.fifths_offset();
        let step = [
            Step::F,
            Step::C,
            Step::G,
            Step::D,
            Step::A,
            Step::E,
            Step::B,
        ][(t + 1).rem_euclid(7) as usize];
        let alter = (t + 1).div_euclid(7) as i8;
        Key {
            tonic: step,
            alter,
            mode,
        }
    }
}

impl Instrument {
    pub const PIANO: Instrument = Instrument {
        program: 0,
        percussion: false,
    };
}

impl Part {
    pub fn new(id: impl Into<String>) -> Part {
        Part {
            id: id.into(),
            name: None,
            instrument: Instrument::PIANO,
            voices: vec![Voice::default()],
        }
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
            parts: Vec::new(),
        }
    }
}
