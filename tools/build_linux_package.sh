#!/usr/bin/env bash
set -euo pipefail

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
TARGET="${APL_LINUX_TARGET:-x86_64-unknown-linux-gnu}"
DIST="${APL_LINUX_DIST:-$ROOT/dist/APL-linux-x64}"
ABS_BUILD="${APL_LINUX_ABS_BUILD:-$ROOT/build/abs-linux-package}"

if [[ "$TARGET" != "x86_64-unknown-linux-gnu" ]]; then
  echo "unsupported APL Linux target: $TARGET" >&2
  exit 2
fi

"$ROOT/tools/build_linux.sh"
CLI="$ROOT/target/$TARGET/release/apl"
CLI_LIBRARIES="$(dirname "$CLI")/libraries"

rm -rf "$DIST" "$ABS_BUILD" "$CLI_LIBRARIES"
mkdir -p "$DIST/libraries" "$CLI_LIBRARIES"

# Build the shipped APL modules beside the compiler.  The compiler resolves
# `include >> name` relative to its own libraries directory when a source is
# outside a project tree, which keeps this archive self-contained.
while IFS= read -r name; do
  [[ -z "$name" || "$name" == \#* ]] && continue
  # Win32 bindings are intentionally excluded from the Linux distribution.
  # They depend on user32/kernel32 and can make a cross-build spend time
  # lowering an API that cannot be linked on this target.
  [[ "$name" == "windows" || "$name" == "winABS" ]] && continue
  "$CLI" build-lib "$ROOT/libraries/$name.apl" "$CLI_LIBRARIES/$name.aplmod"
done < "$ROOT/libraries/release.txt"

# ABS is itself an APL program.  Compile it with the same Linux compiler and
# ship the resulting native core with a tiny POSIX launcher.
"$CLI" compile-auto-release "$ROOT/tools/abs/abs.apl" "$ABS_BUILD"
cp "$ABS_BUILD/target/$TARGET/release/abs_compiled_native" "$DIST/abs_core"
cp "$CLI" "$DIST/apl"
cp "$ROOT/tools/abs/abs" "$DIST/abs"
cp "$ROOT/tools/abs/abs.sh" "$DIST/abs.sh"
cp "$CLI_LIBRARIES"/*.aplmod "$DIST/libraries/"
for metadata in "$ROOT"/libraries/*.metadata.toml; do
  name="$(basename "$metadata")"
  [[ "$name" == "windows.metadata.toml" || "$name" == "winABS.metadata.toml" ]] && continue
  cp "$metadata" "$DIST/libraries/"
done
if [[ -d "$ROOT/libraries/source" ]]; then
  cp -R "$ROOT/libraries/source" "$DIST/libraries/"
fi
chmod +x "$DIST/abs_core" "$DIST/apl" "$DIST/abs" "$DIST/abs.sh"

printf 'APL Linux package: %s\n' "$DIST"
printf 'Try: cd %s && ./abs hello\n' "$DIST"
