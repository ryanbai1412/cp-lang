# Design: declarations and checker

Status: design draft, written blind; section 9 compares with contracts 02–03 and code.
Requirements owned (generated from `requirements.toml` `component`; one owner each): `lang.std-ordinary`, `lang.user-libraries-equal`, `diag.one-per-cause`, `diag.first-on-broken-line`, `cost.visible`, `std.user-impls-honoured`, `debug.input-model`

## 1. Responsibilities

- Names: what every identifier in a module means (`scope`), imports, visibility.
- Signatures: every item's declared interface, bounds, domains, roles; never reads a body.
- Bodies: types for every expression, resolved members and calls, inserted conversions,
  error type on failure, diagnostics.
- Facts: per-item facts tools need (types, ranges, loop bounds, representation hints) as a
  plain-data side product; cost notes are computed from facts plus IR proofs.
- Input model: the type of each `read()` site, as data, for validation, stress and shrinking.
- Not: ownership (own), representation choice (link), any std-specific rule.

## 2. Internal layering (enforced by module dependency rules)

```text
names      -> scope, imports, paths
types      -> type terms, unification, subtyping of domains and ranges
traits     -> impl index per trait, bound solving, member lookup     (one implementation, used by
                                                                      signatures and bodies)
signatures -> per item, reads names/types/traits
bodies     -> per item: expressions, statements, patterns, calls; reads signatures only
facts      -> derived from typed bodies
```

Each layer is a module directory with a `mod.rs` re-exporting its surface; arch rules forbid
upward imports. No file over the size cap; each layer has its own unit tests.

## 3. Queries (db design)

`items(file)`, `scope(module)`, `signature(item)`, `impls(trait)`, `providers(name)`,
`body(item) -> TypedBody`, `facts(item)`, `input_model(root)`. A body's inference never
crosses items: a call reads the callee's signature; lambdas are checked inside their item.

## 4. Typed body

```rust
pub struct TypedBody {
    pub item: ItemId,
    pub types: NodeMap<TypeId>,        // every expression node, Error allowed
    pub resolved: NodeMap<Resolution>, // names, members, calls, operators -> declarations
    pub coercions: NodeMap<Coercion>,
    pub diagnostics: Vec<Diagnostic>,
}
```

Invariants: total (every node has a type); accepted means complete (no Error without a
diagnostic at it or a dependency); generic bodies checked once against bounds; std gets no
path not available to user code (no `std.` string compares; G-level grep check).

## 5. Testing the checker in isolation

- A `check` harness: source in, printed typed body (types at marked nodes, resolutions,
  diagnostics) out. Cases are `.cp` files with `// at $n: type ...` markers (I1 × O1), run in
  milliseconds without lowering. This replaces "only via whole pipeline" (2 unit tests today).
- Every spec rule in R02–R09 has check cases; the gap audit counts them (O10).
- Std modules checked with zero diagnostics (O1 over std, blocking).
- Corpus: all accepted programs check with zero diagnostics and no Error types (O5 + O3).

## 6. Budgets

- `body(item)` for a 50-line fn: < 2 ms; `signature`: < 0.2 ms; total 200-line program over the
  std artifact < 50 ms (db design, cold budget 150 ms).

## 7. Alternatives

| Option | Verdict |
|---|---|
| Whole-module inference (HM across items) | better inference, breaks per-item recheck and error locality; rejected |
| Separate checker for std (privileged) | violates `lang.std-ordinary`; rejected |
| Facts and cost engine as a separate crate after IR | costs need both checker facts and IR proofs; facts live here, cost notes are assembled by the api from facts + IR proofs |

## 8. Migration-relevant facts (from research)

570 conformance rows fail in check; half of ownership failures are checker type errors;
2 unit tests over 23.3k lines; 95 `Unbuilt` sites; error model borrowed from old `cpl-diag`.

## 9. Differences from prior designs and code

Compared after drafting with contracts 02 and 03 and `cpl-next-check` (23.3k lines, 2 unit
tests, research/check.md).

| Prior | This draft before comparison | Decision |
|---|---|---|
| `lookup_member` and `solve` live only in declarations; no consumer searches members itself | one `traits` layer for both | same rule; adopt prior's "must never" wording and make it a G-level check |
| Coherence: at most one impl applies | not stated | adopt |
| `FnSignature` with modes, lend clauses, contexts, preconditions, derived result/captures, value params | signature unspecified | adopt as the starting shape; `Derived` result means a body read for a signature, which breaks the firewall: allowed only for program-file fns, which no other module imports |
| Summaries (lends and effects) are part of declarations | not covered | adopt (db and ownership designs use them) |
| No consumer tests a declaration's name; scan for std names outside core; copy-a-std-module test | grep check | adopt the copy test as the `lang.std-ordinary` proof |
| Std built group by group (`std_components`, `std_derived`) | std via artifact | prior is an implementation of std-as-source; the artifact plus lazy per-item queries replaces the group machinery (spike decides) |
| Lowering needs nothing from inference; `Type` has no inference-variable form outside the checker; lowering builds without depending on solver modules | not stated | adopt as dependency rules |
| Count gate: zero untyped expressions without a diagnostic over std, corpus, conformance | invariant only | adopt as O3 count gate |
| Declarations inside bodies, types in bodies that declare (`let a: [0..n]Int`), reflection over fields, closure capture modes | not covered | open language questions, carried to the check gap list |
| Checker tested only through the whole pipeline | isolated check harness with typed-body printing | keep mine |
| Flat 37-module crate | layered modules with arch rules | keep mine |
