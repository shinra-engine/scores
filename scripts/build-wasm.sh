#!/bin/sh
# Build the wasm npm package: dist/package/ and dist/scores-wasm.tgz.
set -eu
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

cargo build --release --target wasm32-unknown-unknown --features wasm
rm -rf dist
mkdir -p dist/package
wasm-bindgen --target web --out-dir dist/package --out-name scores \
    target/wasm32-unknown-unknown/release/scores.wasm

cat > dist/package/package.json <<EOF
{
  "name": "scores",
  "version": "${VERSION}",
  "description": "Music notation compiler: ABC <-> Score IR (WASM)",
  "license": "MIT",
  "repository": { "type": "git", "url": "https://github.com/shinra-engine/scores" },
  "type": "module",
  "main": "./scores.js",
  "types": "./scores.d.ts",
  "exports": {
    ".": { "types": "./scores.d.ts", "default": "./scores.js" },
    "./scores_bg.wasm": "./scores_bg.wasm"
  },
  "sideEffects": false
}
EOF
cp README.md LICENSE dist/package/
tar czf dist/scores-wasm.tgz -C dist package
echo "built scores ${VERSION}: $(du -h dist/package/scores_bg.wasm | cut -f1) wasm"
