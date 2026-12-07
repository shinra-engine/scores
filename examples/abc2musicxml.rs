//! Convert ABC to MusicXML: `cargo run --example abc2musicxml -- in.abc > out.musicxml`.

fn main() {
    let path = std::env::args().nth(1).expect("usage: abc2musicxml in.abc");
    let src = std::fs::read_to_string(&path).expect("cannot read the ABC file");
    let score = scores::abc::parse(&src).unwrap_or_else(|e| panic!("{e:?}"));
    print!("{}", scores::musicxml::emit(&score));
}
