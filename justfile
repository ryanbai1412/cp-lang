# CP Lang task runner. Run `just` to list recipes.
set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

# The local fast gate (handbook/design/v3/reference.md R-L3): arch, fmt, affected tests.
check:
    cargo xtask check

# The old fast gate, which nightly.yml's gate parts run.
# The commit tier (the pre-commit hook): only what the staged paths reach.
# The wall-clock budgets (CI: nightly `timing`; they report, never block).
# The freeze's behaviour half, when a path since `base` reaches the old pipeline
# Run one normative spec gate, e.g. `just spec-gate mutants --n 12`.
spec-gate *args:
    uv run --quiet python scripts/spec-gate.py {{args}}

# The mutation score of one file against its tests (CI: nightly `dap-mutants`).
mutation-score *args:
    uv run --quiet python scripts/mutation-score.py {{args}}

# Every std conformance case and std doc example as C++ under ASan, UBSan and
# _GLIBCXX_DEBUG; fails on any report (CI: nightly `std-sanitize`).
# LSP request latency, in release (CI: nightly `lsp-latency`).
# `cpl` cold-start time, in release (CI: nightly `lsp-latency`).
# The CLI's golden and contest tests (CI: ci.yml `cli`).
# `cpl b -c` through this OS's real clipboard and back (CI: ci.yml `cli`).
# Each editor's smoke test against the built `cpl` (CI: ci.yml `neovim`, `editors`).
# Emacs on this OS, for emacs-smoke and the fresh-home setup test (CI: ci.yml `tests`, `cli`, `editors`).
# Parse the tree-sitter grammar's smoke corpus.
# Every generated grammar against the lexer over the conformance cases; `engines` (comma-separated,
# e.g. `vim,emacs`) must run there, not be skipped (CI: ci.yml `neovim`, `editors`).
# The VS Code extension's unit, grammar and host tests (CI: ci.yml `vscode`).
# The VS Code extension's tests in a real host, under xvfb when there is one.
# The stress and time-travel debugger tests (CI: nightly.yml `loop`).
# Neovim's stress loop and nvim-dap time travel against debug cpl (CI: nightly.yml `loop`).
# Lint every workflow with actionlint and shellcheck (the checks gate runs it).
workflow-lint:
    command -v shellcheck >/dev/null || { echo "workflow-lint: needs shellcheck on PATH"; exit 1; }
    actionlint

# The JetBrains plugin (CI: nightly.yml, release.yml). The fetch is the one retried
# step, network only; the build and tests then run once, offline.
# Run Gradle tasks in the JetBrains plugin, offline against the prefetched mirror.
# Verify the built plugin against IntelliJ IDEA Community and Ultimate (downloads both).
# The LSP handshake the JetBrains plugin starts, against debug cpl.
# Follow getting-started from a fresh install on this OS (CI: nightly.yml `install-cli`).
test *args:
    cargo nextest run --workspace "$@"

# Run zero-cost abstraction + corpus runtime (including perf.cp) benchmarks (not in fast gate).
# Run only the zero-cost abstraction benchmark suite.
# Run only the corpus runtime benchmark suite (writes research/perf/corpus-p95-results.json).
# Alias for `just conform`.
# This tree's cpl and cpl-driver with the std each reads, in one dir (bin.yml keeps main's per SHA).
# Main's cpl and cpl-driver as CI built them at SHA, run on that SHA's std; prints their dir.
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

# Check each v03 --max input reaches its port's Bounds against research/corpus-max-short.json (--write records it).
corpus-max-short *args:
    uv run python scripts/corpus.py max-short {{args}}

# Check each dream.cp's C++ is under 32 KB against research/dream-over-32kb.json (--write records it).
corpus-dream-sizes *args:
    uv run python scripts/corpus.py dream-sizes {{args}}

# Drop the g++ cache's binaries unused since `since` (epoch seconds); CI runs it before saving the cache.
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

# Land HEAD on main: rebase on origin/main, arch against it, push (R-L4).
land:
    cargo xtask land

# Which tests a change to these paths selects in the commit tier.
# The newest main commit no worse than the last edge on the shipping checks.
# Run the scripts' own tests.
script-tests:
    uv run python -m unittest scripts/test_*.py

