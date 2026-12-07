use scores::abc;
use scores::ir::*;

fn zero_spans(mut s: Score) -> Score {
    let z = Span { start: 0, end: 0 };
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
            | Event::Bar { span, .. } => *span = z,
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

/// parse -> emit -> parse gives the same IR.
fn round_trip(src: &str) -> Score {
    let a = abc::parse(src).unwrap_or_else(|e| panic!("{e:?}"));
    let text = abc::emit(&a);
    let b = abc::parse(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    assert_eq!(zero_spans(a.clone()), zero_spans(b), "emitted:\n{text}");
    a
}

fn events(s: &Score) -> &[Event] {
    &s.parts[0].voices[0].events
}

fn notes(s: &Score) -> Vec<(i32, Frac)> {
    events(s)
        .iter()
        .filter_map(|e| match e {
            Event::Note { pitch, dur, .. } => Some((pitch.midi(), *dur)),
            _ => None,
        })
        .collect()
}

#[test]
fn header_and_scale() {
    let s = round_trip("X:1\nT:Scale\nM:4/4\nL:1/8\nQ:1/4=96\nK:C\nCDEF GABc|c'2 C,2 z4|]\n");
    assert_eq!(s.title.as_deref(), Some("Scale"));
    assert_eq!(
        s.tempo,
        Some(Tempo {
            beat: Frac::new(1, 4),
            bpm: 96
        })
    );
    let midi: Vec<i32> = notes(&s).iter().map(|n| n.0).collect();
    assert_eq!(midi, [60, 62, 64, 65, 67, 69, 71, 72, 84, 48]);
    assert_eq!(notes(&s)[8].1, Frac::new(1, 4));
}

#[test]
fn key_signature_and_measure_accidentals() {
    // D major: F and C sharp. `=F` cancels until the bar line; F in another
    // octave is unaffected.
    let s = round_trip("X:1\nK:D\nF =F f F|F|]\n");
    let midi: Vec<i32> = notes(&s).iter().map(|n| n.0).collect();
    assert_eq!(midi, [66, 65, 78, 65, 66]);
}

#[test]
fn flats_and_modes() {
    let s = round_trip("X:1\nK:Bb\nB E e ^A|]\n");
    let midi: Vec<i32> = notes(&s).iter().map(|n| n.0).collect();
    assert_eq!(midi, [70, 63, 75, 70]);
    let dor = abc::parse("X:1\nK:Ddor\nB|]").unwrap();
    assert_eq!(dor.key.fifths(), 0);
    let fsm = abc::parse("X:1\nK:F#m\nE|]").unwrap();
    assert_eq!(fsm.key.fifths(), 3);
}

#[test]
fn lengths_chords_ties_broken() {
    let s = round_trip("X:1\nM:3/4\nL:1/8\nK:G\nA3/2B/ [GBd]2- [GBd] | A>B c<d e//e//e/ |]\n");
    let ev = events(&s);
    match &ev[2] {
        Event::Chord {
            pitches, dur, tie, ..
        } => {
            assert_eq!(pitches.len(), 3);
            assert_eq!(*dur, Frac::new(1, 4));
            assert!(*tie);
        }
        e => panic!("{e:?}"),
    }
    let n = notes(&s);
    assert_eq!(n[0].1, Frac::new(3, 16));
    assert_eq!(n[1].1, Frac::new(1, 16));
    assert_eq!(n[2].1, Frac::new(3, 16)); // A>
    assert_eq!(n[3].1, Frac::new(1, 16)); // >B
    assert_eq!(n[4].1, Frac::new(1, 16)); // c<
    assert_eq!(n[5].1, Frac::new(3, 16)); // <d
    assert_eq!(n[6].1, Frac::new(1, 32));
}

#[test]
fn skips_decorations_and_annotations() {
    let s = round_trip("X:1\nK:C\n% comment\n\"Am\"!trill!~A (B c) {g}d|]\nw: la la la la\n");
    assert_eq!(notes(&s).len(), 4);
}

#[test]
fn errors_point_at_source() {
    let src = "X:1\nK:C\nAB (3cde|]";
    let e = abc::parse(src).unwrap_err();
    assert!(e.message.contains("tuplet"));
    assert_eq!(&src[e.span.start as usize..e.span.end as usize], "(3");
    assert!(abc::parse("X:1\nT:no key\n").is_err());
}

#[test]
fn spans_are_utf16() {
    let src = "X:1\nT:小星星\nK:C\nC D|]";
    let s = abc::parse(src).unwrap();
    let Event::Note { span, .. } = &events(&s)[1] else {
        panic!()
    };
    let u16: Vec<u16> = src.encode_utf16().collect();
    assert_eq!(
        String::from_utf16(&u16[span.start as usize..span.end as usize]).unwrap(),
        "D"
    );
}

#[test]
fn ir_json_shape() {
    let s = abc::parse("X:1\nK:C\n^c/|]").unwrap();
    let v = serde_json::to_value(&events(&s)[0]).unwrap();
    assert_eq!(v["kind"], "note");
    assert_eq!(v["pitch"]["step"], "C");
    assert_eq!(v["pitch"]["alter"], 1);
    assert_eq!(v["dur"]["den"], 16);
}
