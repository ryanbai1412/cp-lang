# Design: diagnostics

Status: design draft, written blind; section 8 compares with prior designs and code.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `diag.names-place-rule-fix`; serves `fix.engine`, `editor.incomplete-files`, `cost.visible`.

## 1. Responsibilities

- One `Diagnostic` type, one registry of codes, one renderer (text and JSON), one fix format.
- Rules that make errors useful: one per root cause, first at the broken place, each naming
  place, rule and fix.
- Not responsible for detecting errors: each stage detects its own and reports through this.

## 2. Model

```rust
pub struct Diagnostic {
    pub code: Code,                 // registered: E0602, L0414, W..., ICE
    pub severity: Severity,         // Error | Warning | Note (lints have a level from config)
    pub at: SourceId,               // (ItemId, local node) or a syntax span; never a line number
    pub message: Message,           // template id + typed arguments, rendered once
    pub rule: Option<RuleId>,       // spec rule the error cites, e.g. R05.3.2
    pub labels: Vec<(SourceId, Message)>,
    pub fixes: Vec<Fix>,            // Fix { title, edits, safety: Safe | NeedsChoice }
    pub cause: Option<CauseKey>,    // root-cause key for dedup (section 3)
}
```

- `Code` registry: a `codes.toml` (or Rust table) with code, stage, severity, message template,
  rule id, doc example. `spec/diagnostics.md` is generated from it (O10 table sync).
- Arguments are typed (`Type`, `Name`, `Span`, `Int`), so the renderer formats types with the one
  type printer and the JSON keeps structure.

## 3. One error per root cause

- **Poison, don't guess.** When an expression fails, its type becomes `Error`; every rule that
  sees `Error` stays silent. A name that fails to resolve declares an error binding, so later
  uses do not report again.
- **Cause keys.** Errors derived from the same unresolved name, failed import, unparsed region
  or broken signature carry the same `CauseKey`; the collector keeps the first per key.
- **Stage gating.** A body whose syntax has errors reports syntax errors and still type-checks
  the parts that parsed (for hover and completion), but suppresses type errors inside the broken
  region. A signature error suppresses errors at call sites that depend on it.
- **Measured:** cascade rate over seeded mistakes (testing 2.2), target <= 2%.

## 4. First error on the broken line

- Parser recovery anchors errors at the earliest token that cannot continue, not at the
  synchronization point.
- Type errors report at the expression the user wrote wrong, decided by a fixed blame order:
  explicit annotation > argument vs parameter > operand vs operator > inferred binding. Inference
  never blames a use far from the definition without a label at the definition.
- **Measured:** seeded mistakes with known line, target >= 99.5%.

## 5. Fixes

- A fix is an `EditSet` from the api's edit engine. `Safe` means the program's meaning is
  unchanged except for removing the error; `NeedsChoice` lists choices.
- Every fix is tested by applying it (testing 2.2): error gone, no new error.

## 6. Rendering

- Text: `file:line:col: error[E0602]: message`, the source line with carets, labels, `rule:`
  line linking the spec, `fix:` lines. Same text in CLI, LSP (message + related information) and
  playground.
- JSON: the api schema; consumers never assemble messages from parts.

## 7. Invariants and checks

- Every emitted code is registered; every registered code has a case (I1) and a doc example.
- Every `at` and label resolves to a span in a file of the snapshot.
- No two diagnostics with the same `CauseKey` survive collection.
- Diagnostics are a function of the snapshot (order sorted by place, then code).

## Journey findings

- F2.1: each registry row carries a `learn` link to the handbook section that teaches the rule,
  beside the spec rule id; the renderer prints it after `rule:`.
## 8. Differences from prior designs and code

Compared after drafting with `crates/cpl-diag` (4,729 lines), `spec/diagnostics.md`,
`handbook/design/architecture-invariants.md` and contract 3.

| Prior | This draft before comparison | Decision |
|---|---|---|
| Registry holds verified trigger and fix examples per code; `cpl explain <CODE>` reads it | registry with template, rule, doc example | adopt: each code's trigger and fix are cases run by the case runner |
| Foreign-language habits as data rows (spelling, help, mistake program) | habits only as a test input | adopt: `habits` table owned here, its rows are I5 operators in testing |
| Usage errors for CLI flags share one wording table | not covered | adopt as part of the registry (code family for usage, exit 2) |
| Editor `view` object (pre-laid-out report) | not covered | belongs to the api's JSON schema, not diagnostics; move there |
| "Accepted means complete": no error type without a diagnostic at it or at a node it depends on | poison only | adopt both directions; checked by O3 on every run |
| Later layer never reports on a node an earlier layer rejected | stage gating per broken region | same rule, adopt prior wording |
| Types written as the program writes them, anonymous domains by their ends | one type printer | adopt as the printer's spec |
| Retired codes never reused; reserved codes; families E00–E09, W, L, R | not covered | adopt |
| `spec/diagnostics.md` hand-written, held to the compiler by `catalogue.rs` | spec generated from the registry | keep mine: one source, generated table; the test becomes G-level table sync |
| Lints share the registry | lints separate | adopt: one registry for E, W, L, R |
| No cause keys; cascade rate measured by `recovery.rs` | `CauseKey` dedup | keep mine, measured by the same metric |
