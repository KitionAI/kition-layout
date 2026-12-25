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
# The engine has one font compiled in and knows what the others hold
# (crates/support/fonts/src/to_come.rs): the editor gives it the files a layout's text needs, and
# shows a family in its own face in the font menu with some of them. The kit's own fonts come from
# the repository; the others from the kition-fonts checkout next to it, or KITION_FONTS_DIR: a CJK
# face for Chinese and Japanese text, one for Korean, of which the CJK face has almost nothing, and
# the four OFL families Kition's designs use (Inter, Lora, JetBrains Mono, Bricolage Grotesque).
# Each comes with its licence.
fonts="${KITION_FONTS_DIR:-$repo/../kition-fonts}/fonts"
rm -rf "$web/public/resources/fonts"
mkdir -p "$web/public/resources/fonts"
cp "$repo"/assets/fonts/*.ttf "$repo"/assets/fonts/OFL-*.txt "$web/public/resources/fonts/"
copy() { # <font file in the checkout> <licence file beside it> <licence name in the package>
  if [ -f "$fonts/$1" ]; then
    cp "$fonts/$1" "$web/public/resources/fonts/"
    cp "$fonts/${1%/*}/$2" "$web/public/resources/fonts/$3"
  else
    echo "warning: no $1 in the kition-fonts checkout at $fonts" >&2
  fi
}
copy droid-sans-fallback/DroidSansFallbackFull.ttf NOTICE DroidSansFallback-NOTICE.txt
copy nanum-gothic/NanumGothic-Regular.ttf OFL.txt NanumGothic-OFL.txt
copy inter/Inter-Variable.ttf OFL.txt Inter-OFL.txt
copy lora/Lora-Variable.ttf OFL.txt Lora-OFL.txt
copy jetbrains-mono/JetBrainsMono-Variable.ttf OFL.txt JetBrainsMono-OFL.txt
copy bricolage-grotesque/BricolageGrotesque-Variable.ttf OFL.txt BricolageGrotesque-OFL.txt
