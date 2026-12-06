# scores

A music-notation compiler in Rust, compiled to WebAssembly.

Front ends parse a notation into one format-neutral **Score IR**; back ends
emit a notation from it.

```
ABC      ──parse──▶ ┐                    ┌──▶ ABC
MusicXML  (planned) ├──▶  Score IR  ─────┼──▶ MusicXML (planned)
MIDI      (planned) ┘   (src/ir.rs)      └──▶ JS objects (wasm)
```

- Pitches in the IR are absolute: the key signature and measure accidentals
  are already applied. Durations are exact fractions of a whole note.
- Every event carries a `span` into the source text, in UTF-16 code units, so
  `src.slice(span.start, span.end)` works in JavaScript.
- Unsupported notation is a `ParseError` with a span, not silently dropped
  music. Decorations, chord symbols, slurs, grace notes and lyrics are skipped.

## ABC support (v0.1)

| Supported | Not yet (error) |
|---|---|
| `X T M L Q K` header, modes (`Am`, `Ddor`, `F#mix` …) | more voices (`V:`) |
| notes, `^ _ =` accidentals, `'` `,` octaves | tuplets `(3` |
| lengths `2` `/` `//` `3/2` `/4` | variant endings `[1` `|2` |
| rests `z` `x`, chords `[CEG]2`, ties `-` | inline fields `[K:…]` |
| broken rhythm `>` `<` | mid-tune `M: L: K: Q:` |
| bars `| || |] [| |: :| ::` | multi-measure rests `Z` |

## JavaScript

Each release attaches `scores-wasm.tgz`, an npm package built with
`wasm-bindgen --target web`. Install it straight from the release:

```sh
npm install https://github.com/shinra-engine/scores/releases/download/v0.1.0/scores-wasm.tgz
```

```ts
import init, { parseAbc, toAbc, type Score } from 'scores';

await init(); // fetches scores_bg.wasm; call in the browser only
const score: Score = parseAbc('X:1\nK:D\nFAd2|]');
for (const e of score.events) if (e.kind === 'note') console.log(e.pitch);
const text = toAbc(score);
```

`parseAbc` throws `{ message, span }` on error.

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

## Release

Bump `version` in `Cargo.toml`, then push a matching tag:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

CI (`.github/workflows/release.yml`) builds the image, copies `dist/` out of
the container, and creates the GitHub release with `scores-wasm.tgz`.
