#!/bin/sh
# Builds the web page into out/web; smaller and slower to build with PROFILE=web. Look at it with: python3 web/serve.py
set -e
cd "$(dirname "$0")"
here="$(pwd -P)"; home="$(dirname "$here")"      # folder names of this computer stay out of the page
LUXPAINT_PUBLIC=1 RUSTFLAGS="-C target-feature=+simd128 --remap-path-prefix=$here=. --remap-path-prefix=$home=.." ./dev.sh cargo build --profile "${PROFILE:-release}" --offline --target wasm32-unknown-unknown --manifest-path app/Cargo.toml
mkdir -p out/web
.tools/bin/wasm-bindgen --target web --no-typescript --out-dir out/web target/wasm32-unknown-unknown/"${PROFILE:-release}"/luxpaint.wasm
cp web/index.html web/both.html web/engine.js web/icon.png out/web/
# the licences of what is inside belong beside the page
./dev.sh cargo metadata --format-version 1 --offline --filter-platform wasm32-unknown-unknown --manifest-path app/Cargo.toml | python3 -B app/licences.py out/web/licences.txt
{ printf '\n\n%s\n\nInter, the font\n\n' "$(printf '=%.0s' $(seq 80))"; cat app/fonts/Inter-LICENSE.txt; } >> out/web/licences.txt
ls -l out/web | awk 'NR > 1 { print $5, $9 }'
