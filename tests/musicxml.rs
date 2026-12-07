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
fn chords_numerals_and_text_go_out_as_what_they_are() {
    let x = xml();
    // A chord symbol: a <harmony> to play and transpose, shown as written.
    assert!(
        x.contains(
            "<harmony placement=\"above\">\n        <root>\n          <root-step>C</root-step>\n        </root>\n        <kind text=\"-7\">minor-seventh</kind>\n      </harmony>"
        ),
        "{x}"
    );
    // A polychord: one <harmony>, the upper chord then the lower.
    assert!(
        x.contains(
            "<root-step>B</root-step>\n          <root-alter>1</root-alter>\n        </root>\n        <kind text=\"dim\">diminished</kind>\n        <root>\n          <root-step>C</root-step>\n        </root>\n        <kind text=\"7\">dominant</kind>"
        ),
        "{x}"
    );
    // A Roman numeral: a <harmony> numeral, the figures in the kind's text.
    assert!(
        x.contains(
            "<harmony placement=\"below\">\n        <numeral>\n          <numeral-root text=\"i\">1</numeral-root>\n          <numeral-key>\n            <numeral-fifths>-6</numeral-fifths>\n            <numeral-mode>minor</numeral-mode>\n          </numeral-key>\n        </numeral>\n        <kind text=\"7\">minor-seventh</kind>\n      </harmony>"
        ),
        "{x}"
    );
    // Other text stays words.
    assert!(x.contains("<words>Allegro</words>"));
    assert!(!x.contains("<words>C-7</words>"));
    assert!(x.contains("<work-title>Edge cases &amp; &lt;escapes&gt;</work-title>"));
}

#[test]
fn numerals_keep_their_figures_as_written() {
    let src = "X:1\nL:1/4\nK:G\n\"_V65\"F \"_V6/5\"F \"_V7(65)\"F \"_V65/V\"^c \"_viiø43\"c \"_bVI\"E \"_Ger65\"E \"_It6\"E|]\n";
    let x = musicxml::emit(&abc::parse(src).unwrap());
    let pairs: Vec<(&str, &str, &str)> = x
        .split("<numeral-root text=\"")
        .skip(1)
        .map(|h| {
            let root = &h[..h.find('"').unwrap()];
            let k = &h[h.find("<kind text=\"").unwrap() + 12..];
            let text = &k[..k.find('"').unwrap()];
            let kind = &k[k.find('>').unwrap() + 1..k.find("</kind>").unwrap()];
            (root, text, kind)
        })
        .collect();
    assert_eq!(
        pairs,
        [
            ("V", "65", "dominant"),
            ("V", "6/5", "dominant"),
            ("V", "7(65)", "dominant"),
            ("V", "65/V", "dominant"),
            ("vii", "ø43", "half-diminished"),
            ("bVI", "", "major"),
            ("Ger", "65", "German"),
            ("It", "6", "Italian"),
        ]
    );
    // ♭VI: the degree lowered.
    assert!(x.contains(
        "<numeral-root text=\"bVI\">6</numeral-root>\n          <numeral-alter>-1</numeral-alter>"
    ));
    // No <inversion>: the figures say it, and a reader would add them again.
    assert!(!x.contains("<inversion>"));
    // A slash chord is still a chord, with its bass.
    let chord = musicxml::emit(&abc::parse("X:1\nK:G\n\"D7/F#\"F|]\n").unwrap());
    assert!(chord.contains("<kind text=\"7\">dominant</kind>\n        <bass>\n          <bass-step>F</bass-step>\n          <bass-alter>1</bass-alter>"));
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
