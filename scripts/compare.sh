#!/usr/bin/env bash
# This tree's cpl-next verdicts against main's tip, owner-tagged: see scripts/compare.py.
# Usage: scripts/compare.sh [--only <parts|file>] [--base <sha>] [--out <file>]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
exec uv run --quiet python scripts/compare.py "$@"
