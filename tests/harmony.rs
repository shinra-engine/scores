use scores::abc::{emit, parse};
use scores::ir::*;

const TUNE: &str = "X:1\nM:4/4\nL:1/4\nK:G\n\"C-7\"\"_ii7\"A \"F7(b9)\"\"_V65\"c \"B♭Δ\"z \"B#dim/C7\"\"^Allegro\"G |\n";

#[test]
fn harmony_is_kept_on_its_events() {
    let score = parse(TUNE).unwrap();
    let voice = &score.parts[0].voices[0];
    let on: Vec<(u32, Place, &str)> = voice
        .harmony
        .iter()
        .map(|m| (m.event, m.place, m.text.as_str()))
        .collect();
    // The text is kept as written, placement sign and quotes aside.
    assert_eq!(
        on,
        vec![
            (0, Place::Chord, "C-7"),
            (0, Place::Below, "ii7"),
            (1, Place::Chord, "F7(b9)"),
            (1, Place::Below, "V65"),
            (2, Place::Chord, "B♭Δ"),
            (3, Place::Chord, "B#dim/C7"),
            (3, Place::Above, "Allegro"),
        ]
    );
    // Roman numerals are spelled in the key: ii and V of G.
    let roots: Vec<Step> = voice
        .harmony
        .iter()
        .filter_map(|m| match &m.harmony {
            Harmony::Roman { numerals } => Some(numerals[0].root.step),
            _ => None,
        })
        .collect();
    assert_eq!(roots, [Step::A, Step::D]);
    assert!(matches!(voice.harmony[5].harmony, Harmony::Poly { .. }));
    assert_eq!(voice.harmony[6].harmony, Harmony::Text);
    // The span covers the quoted text.
    let m = &voice.harmony[0];
    assert_eq!(&TUNE[m.span.start as usize..m.span.end as usize], "\"C-7\"");
}

#[test]
fn harmony_is_written_back_as_written() {
    let abc = emit(&parse(TUNE).unwrap());
    assert!(abc.contains("\"C-7\"\"_ii7\"A"), "{abc}");
    assert!(abc.contains("\"F7(b9)\"\"_V65\"c"), "{abc}");
    assert!(abc.contains("\"B♭Δ\"z"), "{abc}");
    assert!(abc.contains("\"B#dim/C7\"\"^Allegro\"G"), "{abc}");
    let again = parse(&abc).unwrap();
    let h = |s: &Score| -> Vec<(String, Harmony)> {
        s.parts[0].voices[0]
            .harmony
            .iter()
            .map(|m| (m.text.clone(), m.harmony.clone()))
            .collect()
    };
    assert_eq!(h(&again), h(&parse(TUNE).unwrap()));
}
