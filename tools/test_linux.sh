#!/usr/bin/env bash
set -euo pipefail

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
TARGET="${APL_LINUX_TARGET:-x86_64-unknown-linux-gnu}"

if [[ "$TARGET" != "x86_64-unknown-linux-gnu" ]]; then
  echo "unsupported APL Linux target: $TARGET" >&2
  echo "supported target: x86_64-unknown-linux-gnu" >&2
  exit 2
fi

cd "$ROOT"
cargo test -p apl --tests --target "$TARGET" --locked

# Keep the package check opt-in because rebuilding ABS is deliberately more
# expensive than running the acceptance suite.  CI/release jobs can set this
# to 1 for the complete gate.
if [[ "${APL_LINUX_REBUILD_PACKAGE:-0}" == "1" ]]; then
  bash "$ROOT/tools/build_linux_package.sh"
fi

DIST="${APL_LINUX_DIST:-$ROOT/dist/APL-linux-x64}"
if [[ -x "$DIST/abs" && -x "$DIST/apl" ]]; then
  hello="$($DIST/abs hello)"
  [[ "$hello" == "world" ]] || {
    echo "Linux package smoke failed: abs hello returned: $hello" >&2
    exit 1
  }
  check="$($DIST/apl --check "$ROOT/examples/linux_hello.apl")"
  [[ "$check" == "ok: portable linked program" ]] || {
    echo "Linux package smoke failed: apl --check returned: $check" >&2
    exit 1
  }
  printf 'APL Linux acceptance and package smoke: ok\n'
else
  printf 'APL Linux acceptance: ok (package smoke skipped; set APL_LINUX_REBUILD_PACKAGE=1 to rebuild)\n'
fi
