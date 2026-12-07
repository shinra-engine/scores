use scores::{abc, musicxml};

const TUNE: &str = r#"X:1
T:Edge cases & <escapes>
M:6/8
L:1/8
Q:3/8=60
V:pn name="Piano"
V:pn_v2
V:gt name="Guitar" clef=treble-8
V:dr name="Drums" clef=perc
%%percmap F 36
%%percmap g 42 x
K:Ebm
V:pn
|: "C-7""_i7"e3- e2 f | "B#dim/C7"g5 a :: "^Allegro"[ceg]6 | z6 :|
V:pn_v2
|: E,6 | F,6 :: G,3 A,3 | B,6 :|
V:gt
%%MIDI program 25
E,3 B,3 | E3 ^G3 || A,6 | E,6 |]
V:dr
%%MIDI channel 10
[Fg]3 g3 | [Fg]3 g3 | [Fg]3 g3 | F6 |]
"#;

fn xml() -> String {
    musicxml::emit(&abc::parse(TUNE).unwrap())
}

#[test]
fn text_goes_out_as_written() {
    let x = xml();
    // Plain words, the author's spelling, placed as in the ABC.
    assert!(x.contains("<direction placement=\"above\">\n        <direction-type>\n          <words>C-7</words>"), "{x}");
    assert!(
        x.contains(
            "<direction placement=\"below\">\n        <direction-type>\n          <words>i7</words>"
        ),
        "{x}"
    );
    assert!(x.contains("<words>B#dim/C7</words>"));
    assert!(x.contains("<words>Allegro</words>"));
    assert!(!x.contains("<harmony"));
    assert!(x.contains("<work-title>Edge cases &amp; &lt;escapes&gt;</work-title>"));
}

#[test]
fn measures_voices_and_ties() {
    let x = xml();
    let part = |id: &str| {
        let start = x.find(&format!("<part id=\"{id}\">")).unwrap();
        x[start..start + x[start..].find("</part>").unwrap()].to_string()
    };
    let piano = part("P1");
    assert_eq!(piano.matches("<measure ").count(), 4);
    // Two voices: the second follows a backup over the first's measure.
    assert!(piano.contains("<backup>\n        <duration>"));
    assert!(piano.contains("<voice>2</voice>"));
    // e3- e2: a tie from a dotted quarter to a quarter; g5: half tied to eighth.
    assert_eq!(piano.matches("<tie type=\"start\"/>").count(), 2);
    assert_eq!(piano.matches("<tie type=\"stop\"/>").count(), 2);
    // Key of E flat minor: six flats.
    assert!(piano.contains("<fifths>-6</fifths>\n          <mode>minor</mode>"));
    // :: closes one repeat and opens the next.
    assert_eq!(piano.matches("<repeat direction=\"forward\"/>").count(), 2);
    assert_eq!(piano.matches("<repeat direction=\"backward\"/>").count(), 2);
    // Dotted-quarter tempo: 60 × 1.5 = 90 quarters a minute.
    assert!(piano.contains("<beat-unit>quarter</beat-unit>\n            <beat-unit-dot/>"));
    assert!(piano.contains("<sound tempo=\"90\"/>"));
}

#[test]
fn guitar_sounds_on_an_octave_clef_and_drums_are_unpitched() {
    let x = xml();
    // The guitar's E, (written E3) sounds E2: written at pitch, octave clef.
    assert!(x.contains("<clef-octave-change>-1</clef-octave-change>"));
    assert!(
        x.contains("<step>E</step>\n          <alter>-1</alter>\n          <octave>2</octave>")
    );
    assert!(x.contains("<midi-program>26</midi-program>"));
    // Drums: one instrument per sound, notes at their kit places.
    assert!(x.contains("<sign>percussion</sign>"));
    assert!(x.contains("<instrument-name>Bass Drum 1</instrument-name>"));
    assert!(x.contains("<midi-unpitched>43</midi-unpitched>"));
    assert!(
        x.contains("<display-step>G</display-step>\n          <display-octave>5</display-octave>")
    );
    assert!(x.contains("<notehead>x</notehead>"));
}
