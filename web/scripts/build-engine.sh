#!/bin/sh
# Builds the Layout engine (bindings/wasm) to WebAssembly into public/engine, where the
# editor loads it from its own package. Needs wasm-pack.
set -eu
web="$(cd "$(dirname "$0")/.." && pwd)"
repo="$(cd "$web/.." && pwd)"
if toolchain="$(rustc --print sysroot 2>/dev/null)" && [ -d "$toolchain/lib" ]; then
  export DYLD_FALLBACK_LIBRARY_PATH="$toolchain/lib${DYLD_FALLBACK_LIBRARY_PATH:+:$DYLD_FALLBACK_LIBRARY_PATH}"
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$repo/target}"
cd "$repo"
# On CI a job that did not set wasm-pack up (Kition's kit CI's Rust job, where the convergence
# test builds the engine) fetches the release Kition's CI uses.
if ! command -v wasm-pack >/dev/null 2>&1 && [ -n "${CI:-}" ]; then
  version="${WASM_PACK_VERSION:-v0.13.1}"
  bin="${CARGO_HOME:-$HOME/.cargo}/bin"
  mkdir -p "$bin"
  if [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ]; then
    curl -fsSL "https://github.com/rustwasm/wasm-pack/releases/download/$version/wasm-pack-$version-x86_64-unknown-linux-musl.tar.gz" |
      tar -xz --strip-components=1 -C "$bin" "wasm-pack-$version-x86_64-unknown-linux-musl/wasm-pack"
  else
    cargo install wasm-pack --locked --version "${version#v}"
  fi
  export PATH="$bin:$PATH"
fi
wasm-pack build bindings/wasm --target web --release --no-typescript --out-dir "$web/public/engine"
rm -f "$web/public/engine/.gitignore" "$web/public/engine/package.json"
# The files the kit brings that are not in the engine (kit.json `resources`), and their lock, where a
# page reads them that no host keeps them for. The engine has one font compiled in and knows what the
# others hold (crates/support/fonts/src/to_come.rs): the editor gives it the files a layout's text
# needs, and shows a family in its own face in the font menu with some of them.
node "${KITION_SDK_DIR:-$repo/../kition-sdk}/tools/resources.mjs" folder --kit "$repo" --out "$web/public"
