#!/usr/bin/env bash
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
TARGET="${APL_LINUX_TARGET:-x86_64-unknown-linux-gnu}"
PROFILE="${APL_LINUX_PROFILE:-release}"

if ! command -v cargo >/dev/null 2>&1; then
  echo "APL Linux build requires Cargo/Rust in PATH." >&2
  exit 2
fi

if ! command -v cc >/dev/null 2>&1 \
  && ! command -v gcc >/dev/null 2>&1 \
  && ! command -v clang >/dev/null 2>&1; then
  echo "APL Linux native dependencies require a C compiler (cc, gcc, or clang)." >&2
  echo "On Ubuntu, install one with: sudo apt install build-essential" >&2
  exit 2
fi

case "$TARGET" in
  x86_64-unknown-linux-gnu)
    ;;
  *)
    echo "unsupported APL Linux target: $TARGET" >&2
    echo "supported target: x86_64-unknown-linux-gnu" >&2
    exit 2
    ;;
esac

case "$PROFILE" in
  debug|release)
    ;;
  *)
    echo "APL_LINUX_PROFILE must be debug or release." >&2
    exit 2
    ;;
esac

cd "$ROOT"
if [ "$PROFILE" = debug ]; then
  CARGO_PROFILE=dev
else
  CARGO_PROFILE=release
fi
cargo build --package apl --profile "$CARGO_PROFILE" --target "$TARGET" --locked

if [ "$PROFILE" = release ]; then
  BINARY="$ROOT/target/$TARGET/release/apl"
else
  BINARY="$ROOT/target/$TARGET/debug/apl"
fi

if [ ! -x "$BINARY" ]; then
  echo "Cargo completed but did not produce an executable at $BINARY" >&2
  exit 1
fi

chmod +x "$BINARY"
printf 'APL Linux CLI: %s\n' "$BINARY"
printf 'Try: %s --check examples/linux_hello.apl\n' "$BINARY"
