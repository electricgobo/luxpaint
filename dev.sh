#!/bin/sh
# Run a command with the project's own Rust: ./dev.sh cargo build --release
here="$(cd "$(dirname "$0")" && pwd)"
export PATH="$here/.tools/rust/bin:$PATH" CARGO_HOME="$here/.tools/cargo" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$here/target}"
[ -n "$LUXPAINT_PUBLIC" ] || export LUXPAINT_PROJECT="$here"      # where the app finds the engine; a version for handing out has it inside
exec "$@"
