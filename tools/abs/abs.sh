#!/usr/bin/env bash
set -euo pipefail

# Compatibility name retained for scripts written against beta 0.2.
exec "$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/abs" "$@"
