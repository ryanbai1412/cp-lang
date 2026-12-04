# REPO.md

Made from `handbook/design/repo.md` by `repo-layout.py`, which was deleted; nothing regenerates it now (**missing**), so edit both.
Where everything lives: one line per top-level path.

| Path | Holds |
|---|---|
| `AGENTS.md` | The only onboarding entry point: mission, goals, design rules, how agents work, read order. |
| `README.md` | Human introduction: what CP Lang is, install, a short example, links. |
| `REPO.md` | Generated from `handbook/design/repo.md`: one line per top-level path. |
| `handbook/` | How we work: product, process, design, domain charters, RFCs. Start at `handbook/README.md`. |
| `CHANGELOG.md` | User-visible changes per release. |
| `LICENSE-MIT`, `LICENSE-APACHE` | Dual licence: MIT or Apache 2.0. |
| `Cargo.toml`, `Cargo.lock` | Rust workspace. A third-party crate stays only if it adds little build time and clearly pays for itself, measured and logged in decisions.md; today: mimalloc and its build-time C toolchain (decision 318), and stacker for the interpreters' call recursion (decision 656). |
| `mise.toml`, `rust-toolchain.toml` | Pinned toolchains: Rust, Python (uv), Node (pnpm). |
| `pyproject.toml`, `uv.lock` | Python dependencies of the scripts. |
| `package.json`, `pnpm-workspace.yaml`, `pnpm-lock.yaml` | JS workspace: `web/` and `editors/vscode/`. |
| `justfile` | Every task: `setup`, `check`, `test`, `conform`, `gen`, `bench`, `status`, `land`, `site`, `release`. |
| `gen.toml` | Registry of every generated file: generator, inputs, where it is checked. |
| `arch.toml` | The target crate graph and the architecture rules `cargo xtask arch` checks (handbook/design/v2/08-enforcement.md). |
| `arch-allow.toml` | Known violations of `arch.toml`; counts only go down. |
| `xtask/` | `cargo xtask arch`, `check`, `test`, `land`: the dev loop in Rust. |
| `decisions.md` | Every design call, its reason and how to reverse it (moving: see Moves). |
| `.github/` | Workflows: `ci.yml` (every main tip), `ci-slow.yml` (non-blocking reports), `dreams.yml` (every dream on each tip, holds edge), `culprit.yml` (after a red run), `release.yml`, `site.yml`, `os.yml`, `acceptance.yml`, `jetbrains.yml`, `debugger-loop.yml`, `writable-from-docs.yml`; issue templates. |
| `.githooks/` | `pre-commit` (commit tier), `commit-msg`, `pre-push`; `scripts/install-hooks.sh` turns them on. |
| `.cargo/`, `.config/` | Cargo settings and the nextest profiles. |
| `.gitignore`, `.gitattributes` | Ignored build output; line endings and diff drivers. |
| `spec/` | Every rule of the language. |
| `std/` | The standard library. |
| `crates/` | The toolchain (Rust). |
| `corpus/` | Real contest problems. |
| `tests/` | Frozen regression snapshots. |
| `bench/` | Performance harnesses (code only). |
| `examples/` | Runnable example programs. |
| `skills/` | The AI skill. |
| `web/` | Site, docs, playground. |
| `editors/` | Editor integrations. |
| `scripts/` | Gates and maintenance. |
| `tools/` | Standalone tools outside the toolchain. |
| `plan/` | What we are doing next. |
| `research/` | Evidence and history (non-normative). |
