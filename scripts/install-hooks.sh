#!/usr/bin/env bash
# Points this clone's git hooks at .githooks/, so every commit runs
# scripts/check.sh --fast first. Run it once after cloning.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
git config core.hooksPath .githooks
scripts/merge-drivers.sh
echo "hooks installed: pre-commit (guard, rustfmt, cargo xtask arch; seconds) and commit-msg; no pre-push"
