# scores

A music-notation compiler in Rust, compiled to WebAssembly.

Front ends parse a notation into one format-neutral **Score IR**; back ends
emit a notation, or a playback schedule, from it.

```
ABC      ──parse──▶ ┐                         ┌──▶ ABC
MIDI     ──parse──▶ ┴──▶  Score IR  ──────────┼──▶ MIDI
                        (src/ir.rs)           ├──▶ MusicXML (written only)
                                              └──▶ schedule (notes in seconds)
```

## Score IR

A full score: `Score { title, meter, key, tempo, parts }`.

- `Part { id, name, instrument, voices }`: one instrument. `instrument` is a
  General MIDI program (0–127) plus a `percussion` flag (MIDI channel 10),
  the numbering ABC, MusicXML, MIDI files and soundfonts all share.
- `Voice { events, harmony }`: notes, chords, rests and bar lines in time
  order. A part has more than one voice when its lines overlap (piano hands,
  a held note under a moving line).
- `HarmonyMark { event, place, text, harmony, span }`: a chord symbol, Roman
  numeral or other text written on an event. `text` is kept exactly as the
  author wrote it, and every back end writes it back unchanged: keeping one
  spelling is the author's job. `harmony` is what the text was read as, for
  drawing and analysis: a `ChordName` (`Cm7`, `C-7` and `Cmin7` read as one),
  a polychord (`B#dim/C7`), Roman numerals spelled in the key (`V65`, `V6/5`,
  `viiø7/V`, `Ger65`), or plain `Text`.
- Pitches are absolute: the key signature and measure accidentals are already
  applied. Durations are exact fractions of a whole note.
- Every event carries a `span` into the source text, in UTF-16 code units, so
  `src.slice(span.start, span.end)` works in JavaScript.
- Unsupported notation is a `ParseError` with a span, not silently dropped
  music.

## Front ends

**ABC**

| Supported | Not yet (error) |
|---|---|
| `X T M L Q K` header, modes (`Am`, `Ddor`, `F#mix` …) | tuplets `(3` |
| voices `V:id name="…"`, `[V:id]`; each voice is a part | variant endings `[1` `|2` |
| `%%MIDI program N`, `%%MIDI channel 10` (drums) | other inline fields `[K:…]` |
| `%%percmap <note> <GM key> [head]` for drum parts | drum names in `%%percmap` |
| octave clefs `clef=treble-8`, `bass-8` (written an octave up) | |
| notes, `^ _ =` accidentals, `'` `,` octaves | mid-tune `M: L: K: Q:` |
| lengths `2` `/` `//` `3/2` `/4`, broken rhythm `>` `<` | multi-measure rests `Z` |
| rests `z` `x`, chords `[CEG]2`, ties `-` | |
| bars `| || |] [| |: :| ::` | |

Voice ids `X_v2`, `X_v3` … are extra voices of part `X`; the ABC back end
writes multi-voice parts that way. Chord symbols and annotations (`"Cm7"`,
`"_V65"`, `"^Allegro"`) are kept on the note they are written before.
Decorations, slurs, grace notes and lyrics are skipped.

**MIDI** (`midi::parse(bytes, grid)`)

- Each track and channel with notes becomes a part. Its track name and
  program change give the name and instrument; channel 10 is drums.
- Tempo, time signature and key signature come from the first meta events.
  Note times are quantised to `grid` (16 = sixteenth notes).
- Notes that start together form a chord. Overlaps of up to half a chord are
  treated as legato and cut. Longer overlaps open another voice, up to 4 per
  part.
- Notes that cross a bar line are split and tied. Every voice is padded to the
  same number of measures, so the parts line up.

## Back ends

- **ABC:** `abc::emit(&score)`. Each part gets the clef a player expects:
  - drums: `clef=perc`, written at drum-kit places (kick in the bottom space,
    snare on the third space, toms on the staff, hi-hat and cymbals above with
    x heads, pedal hi-hat below), linked to their GM keys with `%%percmap`
    (see `src/drums.rs`);
  - guitars (GM 25–32): `clef=treble-8`, written an octave up;
  - basses (GM 33–40, contrabass): `clef=bass-8`, written an octave up;
  - other parts that sit mostly below G3: `clef=bass`.
- **MIDI:** `midi::emit(&score)`, a Standard MIDI File (format 1). Track 0
  holds the title, tempo, meter and key; each part has its own track, name,
  program and channel (drums on 10). 480 ticks a quarter; repeats are played
  out and tied notes joined, as in playback. Reading it back with
  `midi::parse` gives the same notes at the same times.
- **MusicXML:** `musicxml::emit(&score)`, a MusicXML 4.0 score-partwise
  document for MuseScore, Dorico, Finale and the like. Written only.
  - Chord symbols and polychords go out as `<harmony>` (root, kind, bass,
    degrees), so MuseScore opens them as chord symbols it can play and
    transpose; the author's text rides along in `kind text`.
  - Roman numerals go out as `<harmony>` numerals the way MuseScore's Roman
    numeral analysis reads them: the numeral in `numeral-root`, the rest as
    written (`65`, `ø43`, `65/V`) in `kind text`, which it typesets with the
    figures stacked (V⁶₅). No `<inversion>`: the figures say it.
  - Other text (`"^Allegro"`) goes out as `<words>`.
  - Pitches are written as they sound; guitars and basses get an octave clef
    (`clef-octave-change -1`).
  - Drums are unpitched notes at their drum-kit places with their noteheads,
    one `<score-instrument>` per GM sound.
  - Voices of a part share its measures (`<backup>`); long notes are split
    into tied note symbols; repeats and other bar lines are kept.
  - `cargo run --example abc2musicxml -- in.abc > out.musicxml`
- **Playback:** `schedule::schedule(&score)` puts every note of every part on
  one timeline in seconds. Repeats are expanded and tied notes merged. Each
  note keeps its `part`, `voice` and `event` index, so a player can highlight
  what is sounding.

## JavaScript

Each release attaches `scores-wasm.tgz`, an npm package built with
`wasm-bindgen --target web`. Install it straight from the release:

```sh
npm install https://github.com/shinra-engine/scores/releases/download/v0.5.0/scores-wasm.tgz
```

```ts
import init, {
	parseAbc,
	parseMidi,
	schedule,
	toAbc,
	toMidi,
	toMusicXml,
	gmName,
	type Score
} from 'scores';

await init(); // fetches scores_bg.wasm; call in the browser only
const score: Score = parseAbc('X:1\nK:D\nFAd2|]');
for (const part of score.parts)
	for (const e of part.voices[0].events) if (e.kind === 'note') console.log(e.pitch);
const text = toAbc(score);
const xml = toMusicXml(score); // MusicXML 4.0
const mid: Uint8Array = toMidi(score); // Standard MIDI File

const fromMidi = parseMidi(new Uint8Array(await file.arrayBuffer()), 16);
const { notes, duration } = schedule(fromMidi); // { part, voice, event, midi, start, dur, velocity }[]
gmName(fromMidi.parts[0].instrument.program); // "Electric Guitar (clean)"
```

`parseAbc` throws `{ message, span }` on error; `parseMidi` throws an `Error`.

## Build

Everything runs in one single-stage Docker image: `cargo fmt --check`,
clippy, tests, then `scripts/build-wasm.sh`, which writes `dist/package/` and
`dist/scores-wasm.tgz`.

```sh
docker build -t scores .
docker create --name scores scores
docker cp scores:/app/dist ./dist
docker rm scores
```

A small CLI converts a MIDI file to ABC:

```sh
cargo run --example mid2abc -- song.mid 16 > song.abc
```

## Release

Bump `version` in `Cargo.toml`, then push a matching tag:

```sh
git tag v0.5.0 && git push origin v0.5.0
```

CI (`.github/workflows/release.yml`) builds the image, copies `dist/` out of
the container, and creates the GitHub release with `scores-wasm.tgz`.
