#!/usr/bin/env bash
set -euo pipefail

ROOT="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
CORE="${ABS_CORE:-$ROOT/abs_core}"
APL="${APL_COMPILER:-$ROOT/apl}"

if [[ ! -x "$CORE" ]]; then
  echo "ABS: Linux core executable not found: $CORE" >&2
  echo "Build tools/abs/abs.apl with the Linux APL compiler first." >&2
  exit 1
fi
if [[ ! -x "$APL" ]]; then
  echo "ABS: Linux APL compiler not found: $APL" >&2
  exit 1
fi

command="${1-}"
first="${2-__ABS_EMPTY__}"
second="${3-__ABS_EMPTY__}"
third="${4-__ABS_EMPTY__}"
exec "$CORE" -1 "$command" -2 "$first" -3 "$second" -4 "$third" -5 "$APL"
