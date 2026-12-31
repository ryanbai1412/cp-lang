#!/usr/bin/env bash
# Run once after cloning. Optionally prebuild the isolated gate from HEAD.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
git config core.hooksPath .githooks
scripts/merge-drivers.sh
echo "hooks installed: staged fast checks and commit subject validation"
if [[ ${1:-} == --warm ]]; then
    .githooks/pre-commit --warm
fi
