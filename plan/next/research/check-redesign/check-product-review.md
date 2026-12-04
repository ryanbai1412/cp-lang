**(1) Verdict: not ready for the editor lens.** Rev 2's cause-carrying `Error(ErrId)` is the right core. As written, though, it guarantees (c) only for E9999 and doesn't guarantee (a), (b) or (d).
- Three rules make editor facts worse than they need to be: §4.2 binds `Var` to `Error`, §4.3 says a failed input gives `Error(From)`, and §4.3 makes `Error` match no impl.
- `ErrId` has no meaning across items, and items can't build one at all.
- A depth abort that takes the server down is outside the design.
- §8's gates reward silencing, not facts.

I measured 21 scenarios plus a depth sweep on `target/debug/cpl`, built 12-03 16:02 (may lag 990146dd6), using `cpl check` and hover/completion over `cpl lsp`.

**Scenario walk.** Base file: `add(a,b)`, `main` with `n`, `xs: List<Int>`, a push loop, `total`, `m = add(total,1)`.

| # | Edit | Today (measured) | Where rev 2 puts it | a/b/c/d |
|---|---|---|---|---|
| S1 | `xs.push(i *` | E0101 + E0102: 2 diags, 1 cause | parser; check.md silent | a ✗ |
| S2 | `for x in xs` (no `:`) | 1 E0103, body typed | — | ✓ |
| S3 | `let m = add(total,` | 1 E0101; `m` has no type | §4.3 "result `Error(From)`" keeps `m` untyped, against recovery R1 ("keeps the callee's type") | b ✗ (O3) |
| S4 | rename decl `total`→`tota` | 2× E0201; hover and highlight on the uses: null | §6: one `Unresolved` + diag per use | a ✗ (O6) |
| S5 | `foo(total + 1)` | 1 E0201, `total: Int` | §4.3 fine; R1's "check each argument" has no check.md test | ✓ (untested) |
| S6 | `fn add(a: Int, b: List<` | 2 diags; the header swallows the whole file; hover on `a` and on the body: null | `Cause::Item`, but items can't make an `ErrId` | a ✗ b ✗ (O1) |
| S7 | `var xs = []`, then pushes | fine | §4.2 | ✓ |
| S8 | `print(xs.)` | 1 E0103; completion lists members | §6 zero-width hole | ✓ |
| S9 | `add(total)` | 1 E0303 | §4.3 | ✓ |
| S10 | `0..n` → `0.n` | 1 E0203 at the damage | parse gives a valid but different tree; no `Error` anywhere | ✓ here; class open (O4) |
| S11 | `var xs: List<Int> == []` | 1 E0103; `xs` keeps `List<Int>` | — | ✓ |
| S12/S13 | `read(` / `[` unclosed | 1 E0101 each, rest typed | — | ✓ |
| S14 | `) > Int:` | 1 diag | — | ✓ |
| S15 | `xs.push(foo(` above `xs.push(3)` | E0101 + E0201 | report doesn't see parse damage | a ~ (O7) |
| S16 | `xs.push(foo(1))` **before** `xs.push(3)` | `xs: List<<error>>` | §4.2 keeps `Var~Error` binding | b ✗ (O2) |
| S17 | same two pushes, swapped | `xs: List<Int>` | — | facts depend on statement order |
| S18 | `xs.map(x => )` | 1 E0102 | — | ✓ |
| S19 | `use std.` at EOF | E0206 + E0501 with an empty name + E0107: 3 diags | items; not in plan | a ✗ |
| S20 | parens nested 1000 deep | **SIGABRT in `check`** (300 is fine; `cpl fmt` parses 3000 fine) | no depth rule in check.md | c ✗ d ✗ (O5) |
| S21 | `[m]` domain hover (egoi22p7) | type prints `program@4294967295.0#0` | a sentinel id reaches published types | b ✗ (O12) |

Also: on this binary the report's flagship far-diagnostic repro (egoi22p7 with `==`) gives the same E0403 and E0501 on the *intact* file. Re-verify §0's 275 count before using it as a baseline.

**(2) Objections**

**O1. High: `ErrId` is body-local, yet it crosses item boundaries.**
- §4.1 says `ErrId` "indexes `TypedBody::causes`" and "comes only from `Sink::fail`", and that published types carry `Error(ErrId)` unchanged.
- But items builds broken signature parts (S6, `List<Error>`) and has no `Sink`. And `result_type(scc)` hands a callee's body-local id to its callers.
- Result: a caller's id points into the wrong table, which fails the §4.3 close assertion as a CompilerBug. Renumbering inside the callee's body also breaks the signature cutoff (d).
- Text change in §4.1: "`ErrId` is local to the body that built it. Types crossing an item boundary (signatures, `result_type`, published facts) carry `Ty::Error(ErrId::ITEM)`. A body maps it on read to `Cause::Item(source item)`. items records its own causes in `Signature::causes`. `check.item-errid`: no body-local id appears in a published or signature type."

**O2. High: `Var ~ Error` binding makes facts depend on statement order (S16 vs S17, measured).**
- Text change in §4.2: replace "Unifying `Var ~ Error(e)` binds the variable to `Error(e)`" with: "Unifying `Var ~ Error(e)` succeeds and binds nothing. It records `e` on the variable's origin, and `close` rule 2 uses it only if nothing else fixed the variable. Same for `poison`: open arguments stay open and remember the bound's diagnostic."
- Add test: S16 and S17 both give `xs: List<Int>` and one diagnostic.

**O3. High: "result `Error(From(e))`" erases types that the signature alone determines (S3).**
- recovery.md R1 says a resolved callee keeps its type, and `let x: Int = "a"` keeps `x: Int`. §4.3 says otherwise.
- Text change in §4.3, after "known broken": "...silent. The node's own type still comes from what it does not take from the failed input: the callee's declared result, a written annotation, an operator's fixed result. It is `Error(From(e))` only where the result type is itself derived from the failed input."
- Add tests: `add(total,` → `m: Int`; `let x: Int = "a"` → later `x.` completes `Int` members.

**O4. High: parse damage that leaves no `Error` type has no cause path.**
- §4 propagates only from `Error`-typed nodes. When recovery yields a valid but different tree, downstream mismatches have no `ErrId` to suppress them. Examples: `0.n` (S10), `[H] _`→`[H _`, `.,push`. The report's largest far groups are E0301 (62) and E0302 (56).
- Text change, a new §4.4: "A statement whose subtree holds a parser `Missing`/`Error` node publishes to later statements only:
  - the annotation, or
  - `Error(Parse(span))`.

  Inner nodes keep their types for hover. The ownership pass (`generic`) skips any body whose `causes` is non-empty, `Parse` included."
- Test: run the mutant set with the `cause-local` oracle per damage kind.

**O5. High: no depth policy in the checker; S20 aborts the process.**
- A stack overflow can't be caught by `catch_unwind`. In wasm it kills the worker.
- Text change in §5: "Expression, pattern and type recursion goes through `Check::deeper(|c| ..)`. At a fixed cap it fails once with a 'nested too deep' diagnostic (`Cause::Said`) and gives the subtree `Error`. Same cap natively and in wasm (recovery R6)."
- Add `perf.hostile-growth` to §10 and K0.

**O6. Medium: one diagnostic per unresolved use contradicts (a) on renames (S4).**
- §6: "A name it cannot resolve gets `Unresolved(ErrId)` with one diagnostic". In practice that is one per use. testing.md's `recover.cause-local` exempts any diagnostic that "names a word written there", so the gate can't see this.
- Text change: "Unresolved uses of one spelling in one item share one diagnostic: at the first use, near names attached, the other uses as related spans; those uses get `Unresolved(From(first))`."
- Remove the "names a word" exemption, or count it under `diag.one-per-cause`.

**O7. Medium: `Sink::report` sees only type inputs, not syntax damage.**
- `g(x` with an unclosed paren and arity 3 gives E0101 plus an arity error: both at the damage, one cause. The arity check reads no `Error` type, so nothing drops it. The same gap gives S15's pair.
- Text change in §4.3: "`report(node, msg, inputs)` also drops when `node` or one of its direct children is a parser `Missing`/`Error` node, returning `Parse`."

**O8. Medium: §4.3 has items' impl matching treat `Error` as "matching nothing".**
- On `List<Error>` receivers (S6, S16) that loses method resolution, hover, signature help and completion, and repeats f0e86fb65's lost bound.
- Text change: "`Error` binds any head parameter and fits any head position. One candidate: take it, with bounds on `Error` met silently. Several: `Error(From)`, silently, with `Candidates` recorded."

**O9. Medium: §8's K2 and K3 depend on each other.**
- K2's gate (0 E9999, every `Error` has a cause) can't hold while `zonk` still maps `Var→Error`, and `Cause` has no unsolved variant. K3 is the step that removes that mapping.
- Text change: "K3 (`Origin`, `close`, `zonk` stops mapping) lands before K2, on today's cause-less `Error`. K2 then classifies sites."

**O10. Medium: the ordering optimizes `recover.far` with no facts gate, so silencing everything passes it.**
- The report says "missing facts: not measured". `recover.stable-*` and `recover.missing-typed` are `built = false`, and check.md cites none of them.
- Text change in K0: add "build `recover.stable-before`, `recover.stable-cross-item`, `recover.missing-typed` and the S16/S17 order-independence check on the mutant set, through the api (hover at every identifier), not `cpl check`." The imports.rs panic shows up only on the workspace path.
- Gate each K2–K4 step on "`recover.far` falls **and** no stable row falls".

**O11. Medium: (d) is gated only at K9.**
- While someone types a new fn header, every keystroke is a signature edit. Today that reruns 46 of 89 bodies, std's included. §8 has no latency gate before K9.
- Text change: "`bench.keystroke` (`editor.keystroke-latency`) and `incr.edit-work` gate every K step, not only K9. The std firewall (a user signature edit reruns no std body) moves to K1.5."
- Also gate the cost of `Origin` plus the two snapshots per probe in K3 and K5.

**O12. Low: smaller gaps.**
- Panics are not in the plan. Pull "imports.rs slice" and "probe leaves `resolved` entries" (resolution.md §3's `Mark`) into K0.5. Make `recover.no-internal` count ICE and CompilerBug too, not only E9999.
- Name tokens inside parser `Error` nodes get no resolution, so rename would silently miss them. Text change in §6: "...or the token sits in a parser `Error` node, which `resolve` records as `Unresolved(Parse)`; rename refuses while any same-spelled token is in one."
- §2 cites `recover.cause-local` as the proof of `diag.one-per-cause`, but that requirement's check is `metric.diag-cascade`. Cite both.
- The u32::MAX id in S21's hover means K1's "sentinels go" must cover ids too. Add an invariant: no `@4294967295` in any printed type.

**Missing tests and metrics, in one list:**
- fact stability on mutants, via the api
- an order-independence pair
- a prefix family: every token prefix of 30 solutions, the dominant typing state
- hostile depth in the checker
- ICE/CompilerBug count
- `keystroke` latency on header typing
- a per-commit mutant sample stratified by damage kind with a rotating seed, in place of the fixed 4 files (they pass while 36 of 36 full-run files fail)
- per-cause diagnostic count (`diag-cascade`)