//! Convert a MIDI file to ABC: `cargo run --example mid2abc -- in.mid [grid]`.

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("usage: mid2abc in.mid [grid]");
    let grid = args
        .next()
        .map_or(16, |g| g.parse().expect("grid must be a number"));
    let bytes = std::fs::read(&path).expect("cannot read the MIDI file");
    let score = scores::midi::parse(&bytes, grid).unwrap_or_else(|e| panic!("{e}"));
    for p in &score.parts {
        let notes: usize = p
            .voices
            .iter()
            .flat_map(|v| &v.events)
            .filter(|e| {
                !matches!(
                    e,
                    scores::ir::Event::Rest { .. } | scores::ir::Event::Bar { .. }
                )
            })
            .count();
        eprintln!(
            "{} {:?} program {} drums {} voices {} events {}",
            p.id,
            p.name.as_deref().unwrap_or(""),
            p.instrument.program,
            p.instrument.percussion,
            p.voices.len(),
            notes
        );
    }
    let sch = scores::schedule::schedule(&score);
    eprintln!("{} scheduled notes, {:.1} s", sch.notes.len(), sch.duration);
    print!("{}", scores::abc::emit(&score));
}
