use scores::ir::*;
use scores::{abc, midi, schedule};

const ENSEMBLE: &str = r#"X:1
T:Ensemble
M:4/4
L:1/8
Q:1/4=120
V:fl name="Flute"
V:vc name="Cello"
V:dr name="Drums"
K:G
V:fl
%%MIDI program 73
|: d2 B2 G2 B2 | d4- d4 :|
V:vc
%%MIDI program 42
|: G,,8 | D,,8 :|
[V:dr]
%%MIDI channel 10
|: C,,2 ^F,,2 D,,2 ^F,,2 | C,,2 ^F,,2 D,,2 ^F,,2 :|
"#;

fn strip(mut s: Score) -> Score {
    for e in s
        .parts
        .iter_mut()
        .flat_map(|p| &mut p.voices)
        .flat_map(|v| &mut v.events)
    {
        match e {
            Event::Note { span, .. }
            | Event::Chord { span, .. }
            | Event::Rest { span, .. }
            | Event::Bar { span, .. } => *span = Span { start: 0, end: 0 },
        }
    }
    for m in s
        .parts
        .iter_mut()
        .flat_map(|p| &mut p.voices)
        .flat_map(|v| &mut v.harmony)
    {
        m.span = Span { start: 0, end: 0 };
    }
    s
}

#[test]
fn voices_become_parts_with_instruments() {
    let s = abc::parse(ENSEMBLE).unwrap();
    let names: Vec<_> = s
        .parts
        .iter()
        .map(|p| (p.id.as_str(), p.name.as_deref().unwrap(), p.instrument))
        .collect();
    assert_eq!(
        names,
        [
            (
                "fl",
                "Flute",
                Instrument {
                    program: 73,
                    percussion: false
                }
            ),
            (
                "vc",
                "Cello",
                Instrument {
                    program: 42,
                    percussion: false
                }
            ),
            (
                "dr",
                "Drums",
                Instrument {
                    program: 0,
                    percussion: true
                }
            ),
        ]
    );
    // G major from K: applies to every voice: ^F,, stays F#, d B G plain.
    assert!(s.parts.iter().all(|p| p.voices.len() == 1));
}

#[test]
fn multi_part_round_trip() {
    let a = abc::parse(ENSEMBLE).unwrap();
    let text = abc::emit(&a);
    let b = abc::parse(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    assert_eq!(strip(a), strip(b), "{text}");
    assert!(text.contains("V:fl name=\"Flute\""));
    assert!(text.contains("%%MIDI program 42"));
    assert!(text.contains("%%MIDI channel 10"));
    // Drums on the percussion clef at drum-kit places; the cello is low.
    assert!(text.contains("V:dr name=\"Drums\" clef=perc\n"), "{text}");
    assert!(text.contains("V:vc name=\"Cello\" clef=bass\n"), "{text}");
    assert!(!text.contains("V:fl name=\"Flute\" clef"), "{text}");
    assert!(text.contains("%%percmap F 36\n"), "{text}");
    assert!(text.contains("%%percmap g 42 x\n"), "{text}");
}

#[test]
fn drums_are_written_at_kit_places() {
    // Kick, closed hi-hat (x head), snare: written at kit places, heard as GM keys.
    let src = "X:1\nL:1/4\nV:dr clef=perc\n%%percmap F 36\n%%percmap c 38\n%%percmap g 42 x\nK:C\nV:dr\n%%MIDI channel 10\n[Fg] [cg] F c|]\n";
    let s = abc::parse(src).unwrap();
    let keys: Vec<Vec<i32>> = s.parts[0].voices[0]
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Note { pitch, .. } => Some(vec![pitch.midi()]),
            Event::Chord { pitches, .. } => Some(pitches.iter().map(Pitch::midi).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(keys, [vec![36, 42], vec![38, 42], vec![36], vec![38]]);
    let text = abc::emit(&s);
    assert!(text.contains("[Fg]"), "{text}");
    assert_eq!(strip(s), strip(abc::parse(&text).unwrap()), "{text}");
}

#[test]
fn bass_is_written_an_octave_up() {
    // E1 (MIDI 28), the low string of a bass guitar, is written E2 (`E,,`)
    // under clef=bass-8.
    let src = "X:1\nL:1/4\nV:bs name=\"Bass\" clef=bass-8\nK:C\nV:bs\n%%MIDI program 33\nE,, A,, D, G,|]\n";
    let s = abc::parse(src).unwrap();
    let Event::Note { pitch, .. } = &s.parts[0].voices[0].events[0] else {
        panic!()
    };
    assert_eq!(pitch.midi(), 28);
    let text = abc::emit(&s);
    assert!(text.contains("clef=bass-8"), "{text}");
    assert!(text.contains("E,,2 A,,2 D,2 G,2"), "{text}");
    assert_eq!(strip(s), strip(abc::parse(&text).unwrap()), "{text}");
}

#[test]
fn extra_voices_of_one_part() {
    let src = "X:1\nV:pf name=\"Piano\"\nV:pf_v2\nK:C\nV:pf\nc4 e4|]\nV:pf_v2\nC8|]\n";
    let s = abc::parse(src).unwrap();
    assert_eq!(s.parts.len(), 1);
    assert_eq!(s.parts[0].voices.len(), 2);
    let again = abc::parse(&abc::emit(&s)).unwrap();
    assert_eq!(strip(s), strip(again));
}

#[test]
fn schedule_lines_parts_up_with_ties_and_repeats() {
    let s = abc::parse(ENSEMBLE).unwrap();
    let sch = schedule::schedule(&s);
    // Quarter = 120 -> a whole note is 2 s; each part plays 2 bars twice = 8 s.
    assert!((sch.duration - 8.0).abs() < 1e-9, "{}", sch.duration);
    let flute: Vec<_> = sch.notes.iter().filter(|n| n.part == 0).collect();
    // d2 B2 G2 B2 + tied d4-d4 = 5 notes per pass, twice.
    assert_eq!(flute.len(), 10);
    let tied = flute.iter().find(|n| (n.start - 2.0).abs() < 1e-9).unwrap();
    assert_eq!(tied.midi, 74);
    assert!((tied.dur - 2.0).abs() < 1e-9);
    // Second pass starts at 4 s in every part.
    for p in 0..3 {
        assert!(
            sch.notes
                .iter()
                .any(|n| n.part == p && (n.start - 4.0).abs() < 1e-9)
        );
    }
    assert!(sch.notes.windows(2).all(|w| w[0].start <= w[1].start));
}

// ---- MIDI ----

fn vlq(mut v: u32, out: &mut Vec<u8>) {
    let mut bytes = vec![(v & 0x7f) as u8];
    v >>= 7;
    while v > 0 {
        bytes.push((v & 0x7f) as u8 | 0x80);
        v >>= 7;
    }
    out.extend(bytes.iter().rev());
}

fn track(events: &[(u32, &[u8])]) -> Vec<u8> {
    let mut body = Vec::new();
    for (delta, ev) in events {
        vlq(*delta, &mut body);
        body.extend_from_slice(ev);
    }
    body.extend_from_slice(&[0, 0xff, 0x2f, 0]);
    let mut t = b"MTrk".to_vec();
    t.extend((body.len() as u32).to_be_bytes());
    t.extend(body);
    t
}

/// 480 ticks per quarter, 3/4: a tempo track, a violin track (C5 for a bar,
/// then Bb4 for two beats) and a drum track (kick, snare).
fn sample_midi() -> Vec<u8> {
    let tempo = track(&[
        (0, &[0xff, 0x51, 3, 0x07, 0xa1, 0x20]), // 500000 us = 120 bpm
        (0, &[0xff, 0x58, 4, 3, 2, 24, 8]),      // 3/4
        (0, &[0xff, 0x59, 2, 0xff, 0]),          // F major (1 flat)
    ]);
    let violin = track(&[
        (0, &[0xff, 0x03, 6, b'V', b'i', b'o', b'l', b'i', b'n']),
        (0, &[0xc0, 40]),
        (0, &[0x90, 72, 90]),
        (1440, &[0x80, 72, 0]),
        (0, &[0x90, 70, 90]), // Bb4 for 2 beats
        (960, &[0x80, 70, 0]),
    ]);
    let drums = track(&[
        (0, &[0x99, 36, 100]),
        (480, &[0x89, 36, 0]),
        (0, &[0x99, 38, 100]),
        (480, &[0x89, 38, 0]),
    ]);
    let mut f = b"MThd".to_vec();
    f.extend([0, 0, 0, 6, 0, 1, 0, 3, 0x01, 0xe0]);
    f.extend(tempo);
    f.extend(violin);
    f.extend(drums);
    f
}

#[test]
fn midi_tracks_become_parts() {
    let s = midi::parse(&sample_midi(), 16).unwrap();
    assert_eq!(s.meter, Meter { num: 3, den: 4 });
    assert_eq!(
        s.tempo,
        Some(Tempo {
            beat: Frac::new(1, 4),
            bpm: 120
        })
    );
    assert_eq!(s.key.fifths(), -1);
    assert_eq!(s.parts.len(), 2);
    let violin = &s.parts[0];
    assert_eq!(violin.name.as_deref(), Some("Violin"));
    assert_eq!(
        violin.instrument,
        Instrument {
            program: 40,
            percussion: false
        }
    );
    let drums = &s.parts[1];
    assert!(drums.instrument.percussion);

    // 3/4: C5 fills bar 1; Bb4 takes two beats of bar 2, then a rest pads it.
    let ev = &violin.voices[0].events;
    let Event::Note { pitch, dur, .. } = &ev[0] else {
        panic!("{ev:?}")
    };
    assert_eq!((pitch.midi(), *dur), (72, Frac::new(3, 4)));
    assert!(matches!(ev[1], Event::Bar { .. }));
    let Event::Note { pitch, .. } = &ev[2] else {
        panic!("{ev:?}")
    };
    assert_eq!(
        (pitch.step, pitch.alter),
        (Step::B, -1),
        "flat key spells Bb"
    );
    assert!(matches!(
        ev.last(),
        Some(Event::Bar {
            bar: BarKind::End,
            ..
        })
    ));
}

#[test]
fn midi_notes_crossing_a_bar_are_tied() {
    // Shift the Bb so it starts on beat 3 of bar 1 and lasts 2 beats.
    let mut m = sample_midi();
    // Replace C5's 1440-tick length with 960: bytes 0x8b 0x20 -> 0x87 0x40.
    let i = m.windows(3).position(|w| w == [0x8b, 0x20, 0x80]).unwrap();
    m[i] = 0x87;
    m[i + 1] = 0x40;
    let s = midi::parse(&m, 16).unwrap();
    let ev = &s.parts[0].voices[0].events;
    let tied: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e, Event::Note { tie: true, .. }))
        .collect();
    assert_eq!(tied.len(), 1, "{ev:?}");
    // Through ABC and back: same IR.
    let text = abc::emit(&s);
    let again = abc::parse(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    assert_eq!(strip(s), strip(again), "{text}");
}

#[test]
fn midi_errors() {
    assert!(midi::parse(b"not midi", 16).is_err());
    assert!(midi::parse(&sample_midi(), 5).is_err());
}

#[test]
fn guitar_is_written_an_octave_up() {
    // The low string (E2, MIDI 40) of a nylon guitar is written E3 (`E,`)
    // under clef=treble-8.
    let src = "X:1\nL:1/4\nV:gt name=\"Guitar\" clef=treble-8\nK:C\nV:gt\n%%MIDI program 24\nE, B, E G|]\n";
    let s = abc::parse(src).unwrap();
    let Event::Note { pitch, .. } = &s.parts[0].voices[0].events[0] else {
        panic!()
    };
    assert_eq!(pitch.midi(), 40);
    let text = abc::emit(&s);
    assert!(text.contains("clef=treble-8"), "{text}");
    assert!(text.contains("E,2 B,2 E2 G2"), "{text}");
    assert_eq!(strip(s), strip(abc::parse(&text).unwrap()), "{text}");
}

#[test]
fn midi_written_reads_back_the_same() {
    let a = abc::parse(ENSEMBLE).unwrap();
    let bytes = midi::emit(&a);
    let b = midi::parse(&bytes, 16).unwrap();
    assert_eq!(b.title.as_deref(), Some("Ensemble"));
    assert_eq!(b.meter, a.meter);
    assert_eq!(b.key, a.key);
    assert_eq!(b.tempo, a.tempo);
    let parts = |s: &Score| -> Vec<(Option<String>, Instrument)> {
        s.parts
            .iter()
            .map(|p| (p.name.clone(), p.instrument))
            .collect()
    };
    assert_eq!(parts(&b), parts(&a));
    // The same notes sound at the same times: repeats played out, ties joined.
    let sounding = |s: &Score| -> Vec<(u32, i32, String, String)> {
        let mut v: Vec<_> = schedule::schedule(s)
            .notes
            .iter()
            .map(|n| {
                (
                    n.part,
                    n.midi,
                    format!("{:.4}", n.start),
                    format!("{:.4}", n.dur),
                )
            })
            .collect();
        v.sort();
        v
    };
    let expected = sounding(&a);
    // Played twice: flute 4 + 1 tied, cello 2, drums 8.
    assert_eq!(expected.len(), 2 * (5 + 2 + 8));
    assert_eq!(sounding(&b), expected);
}
