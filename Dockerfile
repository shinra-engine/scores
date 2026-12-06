FROM rust:1

# wasm-bindgen CLI must match the wasm-bindgen crate version pinned in Cargo.toml.
ARG WASM_BINDGEN=0.2.130
RUN rustup target add wasm32-unknown-unknown \
    && rustup component add rustfmt clippy \
    && ARCH=$(uname -m) \
    && curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WASM_BINDGEN}/wasm-bindgen-${WASM_BINDGEN}-${ARCH}-unknown-linux-musl.tar.gz" \
       | tar xz -C /tmp \
    && mv /tmp/wasm-bindgen-${WASM_BINDGEN}-${ARCH}-unknown-linux-musl/wasm-bindgen /usr/local/cargo/bin/ \
    && rm -rf /tmp/wasm-bindgen-*

WORKDIR /app
COPY . .

# Check, test, then build the npm package to /app/dist/scores-wasm.tgz.
RUN cargo fmt --check \
    && cargo clippy --all-targets -- -D warnings \
    && cargo clippy --features wasm --target wasm32-unknown-unknown -- -D warnings \
    && cargo test
RUN sh scripts/build-wasm.sh
