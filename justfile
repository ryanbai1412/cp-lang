# CP Lang task runner. Run `just` to list recipes.
set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# The local fast gate (handbook/process/landing-and-ci.md): arch, rustfmt, clippy, affected tests.
check:
    cargo xtask check

# Run one normative spec gate, e.g. `just spec-gate mutants --n 12`.
spec-gate *args:
    uv run --quiet python scripts/spec-gate.py {{args}}

# The mutation score of one file against its tests (CI: nightly `dap-mutants`).
mutation-score *args:
    uv run --quiet python scripts/mutation-score.py {{args}}

# Lint every workflow with actionlint and shellcheck (the checks gate runs it).
workflow-lint:
    command -v shellcheck >/dev/null || { echo "workflow-lint: needs shellcheck on PATH"; exit 1; }
    actionlint

# nextest on the whole workspace; args go to nextest (e.g. `just test -E "test(lexer)"`).
test *args:
    cargo nextest run --workspace {{args}}

# Before a job stamps target/.ci-sha: drop the fingerprints of changed crates it didn't rebuild (CI: ci.yml).
ci-prune-target:
    bash scripts/ci-prune-target.sh

# Install local git pre-commit and commit-msg hooks.
hooks:
    scripts/install-hooks.sh

# Reserve the next decision number on main and print it (needs CPL_LANE).
next-decision title:
    uv run python scripts/spec-gate.py decisions --reserve --title "{{title}}"

# Check corpus metadata integrity.
corpus-check:
    uv run python scripts/corpus.py check

# Write target/corpus-tests/<id>/NN.{in,ans} from each tests.toml and accepted C++.
corpus-tests-make *args:
    uv run python scripts/corpus.py make {{args}}

# Check each checking port's --max input reaches its port's Bounds against research/corpus-max-short.json (--write records it).
corpus-max-short *args:
    uv run python scripts/corpus.py max-short {{args}}

# Check each dream.cp's C++ is under 32 KB against research/dream-over-32kb.json (--write records it).
corpus-dream-sizes *args:
    uv run python scripts/corpus.py dream-sizes {{args}}

# Run every corpus mode on packages: header, check, package, tests, stress, max, size, lint, dream.
corpus-verify *args:
    uv run python scripts/corpus.py verify {{args}}

# Refresh or check the conformance coverage table.
conformance-coverage *args:
    uv run python scripts/spec-gate.py coverage {{args}}

# Write plan/STATUS.md from every domain's metrics.toml and the open questions.
status:
    uv run python scripts/status.py

# Regenerate every committed generated file (`just gen --check`: fail if stale).
gen *args:
    uv run python scripts/gen.py {{args}}

# Create an isolated git worktree with its own Cargo target directory.
worktree name:
    git worktree add "../cp-lang-{{name}}" -b "{{name}}"
    @echo "Worktree created at ../cp-lang-{{name}} (set CARGO_TARGET_DIR=../cp-lang-{{name}}/target)"

# Land HEAD on main: rebase on origin/main, arch against it, push (handbook/process/landing-and-ci.md).
land:
    cargo xtask land

# Run the scripts' own tests.
script-tests:
    uv run python -m unittest scripts/test_*.py

