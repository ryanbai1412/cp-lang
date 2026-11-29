#!/usr/bin/env bash
# This tree's cpl-next verdicts against main's tip, owner-tagged: see scripts/compare.py.
# Usage: scripts/compare.sh [--only <parts|file>] [--base <sha>] [--out <file>]
# Every case runs as programs.rs runs it: on its own `// input:`, with the C++ built under ASan and
# UBSan. Use this, not a private runner: c455aded9's read past a literal hid from one at -O2 fed
# /dev/null (coordinator 19:28 11-28).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
exec uv run --quiet python scripts/compare.py "$@"
