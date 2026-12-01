# Design: IR and the passes after checking

Status: design draft, written blind; section 9 compares with prior designs and code.
Requirements owned: `own.predictable` (with ownership), `cpp.size`, `engine.agree`,
`build.debug-release-agree`, `cost.visible` (proof records); serves every backend.

## 1. Responsibilities

- One IR data type from lowering to the backends; each stage narrows which node kinds may
  appear, checked by a verifier at every boundary.
- Pure passes `IR -> (IR, Report)`; each declares node kinds in and out.
- Not responsible for type checking (done before) or target syntax (backends).

## 2. Stages

```text
typed body ─lower─> generic(item)        one per item; generic over type params; lend marks
generic ─instantiate─> instance(item, args)   concrete types and layouts
instances* ─link(job)─> program          reachable instances only, roots and strip set from Job
program ─canonical─> canonical           views, iteration, compound assignment, checks explicit
canonical ─own::after─> owned            explicit copies and drops
owned ─opt─> optimized                   inline, check elimination, scalar replace, dedupe
```

- Interpreter runs `owned` (reference semantics, no optimization); engine and C++ run
  `optimized`. Interpreter vs engine agreement therefore tests the optimizer (O2).
- `generic` and `instance` are per-item queries (db design); link and later are per job, cached
  per instance.

## 3. Shape

- Structured control flow (block, if, loop, break/continue with labels, return), not a CFG:
  the C++ emitter must produce readable, small code and every node maps to a source place.
- Places and values separate: `Place` (local, field, index, deref of a view) vs `Value`.
- Every check is a node with a `CheckId`: bounds, overflow, domain, unwrap, division. The api's
  `checks` and cost notes read these; optimization removing one records why (`Proof`), giving
  `Proven` certainty.
- Every node carries a `SourceId`; traps and traces map back through it.

## 4. Invariants (verifier, run after every pass in debug and tests)

- Node kinds allowed for the stage; every local defined before use; types agree at every
  edge; every `CheckId` unique and sourced; every break targets an enclosing loop.
- After `own::after`: every non-copy value is moved or dropped exactly once on every path.
- After `opt`: same observable behaviour (O2 against interpreter; not provable by the verifier).

## 5. Size and speed

- Emit only reachable instances; dedupe instances with equal canonical IR; no std code beyond
  what the program reaches; helpers emitted once.
- Budgets: emitted C++ median <= 32 KB, max <= 64 KB over the corpus (`cpp.size`); link + opt
  < 100 ms for a 500-line program.

## 6. Tests

- Verifier on every corpus program at every stage (C).
- Pass-local cases: IR text in, IR text out, for each pass (I1 × O1) using a printed IR format
  that round-trips.
- O2 interpreter vs engine vs C++; O6 size ratchets per corpus file; O7 node counts after opt.

## 7. Alternatives

| Option | Verdict |
|---|---|
| CFG + SSA IR | better general optimization, worse C++ readability and source mapping; the optimizations needed (check elimination, inlining) work on structured IR. Rejected |
| Separate HIR / MIR / LIR types | stronger typing per stage, three copies of node definitions and printers. Rejected in favour of one type + verifier |
| Interpret the typed tree directly | no IR in the interpreter, but then the interpreter would not share lowering with C++ and agreement tests would test less. Rejected |

## 8. Open questions for spikes

- Why is emitted C++ median 53 KB (research/backends.md)? Spike S-cpp-size: attribute bytes to
  std helpers, instances, checks, formatting.

## 9. Differences from prior designs and code

Compared after drafting with contracts 04–06, `representation.md` and `crates/cpl-next-ir`
(verifiers exist and are kept, research/ir.md).

| Prior | This draft before comparison | Decision |
|---|---|---|
| Expressions are pure: anything that can fail or has an effect is a statement (operands are constants, copies or places) | not specified | adopt: makes check placement, evaluation order and C++ emission simple |
| One traversal API to visit and rebuild a node's children | not specified | adopt: passes cannot forget a child |
| Closed desugaring table, one row per surface form | lowering unspecified | adopt; table synced with the spec (O10) |
| Ownership on both sides of link: lend legality per generic body, copies/drops per instance | `own::after` after canonical only | adopt; ownership design owns both halves |
| Link chooses representations (mode, witness, function-value slot) and never rejects | link only selects reachable instances | adopt: representation choice is link's job; every link error that remains carries the user's call chain |
| Instance identity = (declaration, types, modes, sets, contexts) | (item, type args) | adopt prior |
| Witnesses: run-time values a type carries go as hidden params/results | not covered | adopt |
| Function values as switches over a closed set, not heap closures; factoring instances that differ only by closure is required | not covered | adopt; likely a large part of the C++ size gap (spike S-cpp-size measures) |
| Three stages: raw (interpreter), canonical (needed to run at stated cost), optimized (only faster/smaller) | interpreter on `owned`; canonical = desugar | adopt prior split; interpreter runs raw so agreement covers canonicalization too |
| No rewrite changes which error fires first or moves a trap | "same observable behaviour" | adopt the sharper wording; O2 compares trap kind and place |
| Structured IR, verifier per stage | same | same |
| No pass-local IR text cases or printed IR round trip | present | keep mine |
| No size budget mechanism | dedupe, reachability, ratchets | keep mine |
