# Design: linter and fix engine (`cpl lint`, `cpl fix`)

Status: stage 3 design. Research: `../research/fmt-lint.md`. Spec: `spec/tools/fmt-lint.md`,
`spec/diagnostics.md` (`L....` codes).
Requirements owned (generated from `requirements.toml` `component`; one owner each): `lint.library-declared`, `lint.records`; serves `fix.engine` (owned by api).

## 1. Responsibilities

Runs lint rules over a snapshot and returns diagnostics with fixes. Owns the rule framework,
rule registry (code, name, level, group), level resolution (cp.toml, `with lint(...)`),
library-declared rules (`@lint`), and lint records (before/after/near-miss). Fix application
uses the api's edit engine (`edit::apply_rounds`), shared with `cpl fix`, rename and
refactors. Not its job: computing types, costs or roles (api facts), parsing, or hard-coding
std names (`no-name-gates`).

## 2. Interface

```rust
pub trait Rule { fn meta(&self) -> &RuleMeta; fn check(&self, cx: &LintCx, out: &mut Vec<Diagnostic>); }
pub struct LintCx<'a> { pub file: FileApi<'a>, pub tree: &'a Tree }  // tree + api facts only
pub fn run(snap: &Snapshot, file: &FilePath, levels: &Levels) -> Answer<Vec<Diagnostic>>;
pub struct RuleMeta { pub code: Code, pub name: &'static str, pub level: Level, pub group: Group }
```

Rules read the syntax tree and api facts (`type_at`, `declaration_at`, `implements`, `costs`,
`facts`): checker types, never written types (`lint.records`). Library rules are `@lint`
declarations in library source, compiled to the same `Rule` interface.

## 3. Data flow

snapshot -> rules (built-in + `@lint` from loaded libraries) -> diagnostics with fixes ->
levels applied -> CLI/LSP. `cpl fix`: rounds of (diagnostics -> safe fixes -> apply -> recheck)
until none apply; needs-a-choice fixes are listed, never applied.

- Rules run per item where they can (most do), so an edit reruns only that item's rules;
  whole-file rules (shadowed top-level `let`) run per file.
- Results are cached per snapshot by the api's query layer like any other query, so LSP and
  CLI share them.
- `@lint` rules are compiled when their library's artifact is built (`db.md` section 4).

## 4. Invariants

1. A fix never adds a checker error (recheck after each round; property over the corpus).
2. Every rule has before/after/near-miss records that run as cases.
3. No rule mentions a std name in Rust code (G3 scan); std-specific lints are `@lint` in std.
4. Lints never block a build; levels only change severity.

## 5. Errors

A rule panic is caught per rule: the rule is skipped with one internal diagnostic naming it;
other rules still run. Unknown lint names in cp.toml: a diagnostic with the closest name.

- A fix that would add a checker error is dropped from the round and reported as a bug in
  that rule (the recheck catches it), not applied.
- A `@lint` declaration that does not compile is a diagnostic in the library, not a crash.
- Conflicting fixes in one round (overlapping edits): the first by position wins; the rest wait
  for the next round.

## 6. Budgets

All rules on a 500-line file < 20 ms (they share api answers); crate < 10,000 lines (today
23.8k, 39 rule files).

| What | Budget | Measured |
|---|---|---|
| all rules, 500-line file | < 20 ms | nightly; blocking: api queries issued per rule (counter) |
| `cpl fix` on a 500-line file | < 200 ms | nightly |
| crate size | < 10,000 lines (today 23.8k) | G4 |

## 7. Tests

Records as cases (`lint/<code>/{before,after,near_miss}.cp`) run by the case runner; fix
property (no new errors) and rename-plant property nightly over the corpus (today's 96–98 s
tests); per-rule unit tests only for framework code.

- Blocking: every record (fires on before, quiet on near-miss, after equals before plus the
  fix); the rule registry matches `spec/diagnostics.md` (O10).
- Nightly: fixes never add checker errors; a record still fires renamed and planted in a clean
  program; one item proves what the whole file proves (today's three ~97 s tests).
- Library rules: one `@lint` in a test library behaves exactly like a built-in rule on the same
  records (`lint.library-declared`).

## 8. Alternatives

| Option | Verdict |
|---|---|
| Port 39 rules as Rust over the api | default for rules needing control flow |
| Rewrite std-name rules as `@lint` in std | preferred wherever the rule is about a std API |
| Rules on the old AST (today, 183 `cpl_syntax` uses) | rejected |

## 9. Differences from prior designs and code

Today rules read old checker facts through the old facade and the old AST; cases live in two
places with two runners. Design: one case format, api facts, library rules first-class.

- Kept: rule set and codes, `@lint`, records as the unit of truth.
- Changed: rules over api facts instead of old checker facts; one case format and runner; fix
  rounds through the api edit engine instead of `cpl-lint/src/fix.rs`.
- Deleted: the crate-local case runner and duplicated case directories (351 crate-local lint
  `.cp` files join `spec/conformance/lints`).
