# Stage 4: the strongest objections to each design

Written as by a reviewer who wants each design rejected. Each objection is answered, changes
the design (noted), or becomes a spike.

## api
1. *One api for CLI, LSP and wasm forces the slowest consumer's shape on all.* Answer: the api
   is queries on a snapshot; each consumer calls only what it needs. The cost is one crate edge.
2. *Plain-data result types duplicate compiler types and drift.* Answer: conversions live in one
   module per type; the JSON schema snapshot and corpus-wide O3 (hover type = checker type)
   catch drift.
3. *Opaque `Type` with queries is less convenient for lint than an enum.* Answer: that is the
   point (no tool matches std shapes); the `implements`/`decl` ruling gives every rule a path.

## db
1. *A hand-written query engine without cancellation and durability is a reinvented salsa.*
   Answer: it exists and is small; adding durability and a cancel flag is bounded. The switch
   criterion (editor budget missed) is measured, not argued.
2. *Item granularity breaks when inference needs cross-item information (e.g. return types
   derived from bodies).* Answer: `Derived` result types are allowed only for fns in a program
   file, which nothing imports; the cost is one extra recheck of same-file callers. Spike
   S-body-cost measures it.
3. *An embedded std artifact makes every std edit require rebuilding `cpl`.* Answer: for std
   development, `--std <dir>` uses the on-disk store keyed by std hash; only release binaries
   embed. Design changed: db section 4 states both forms.

## diagnostics
1. *Cause keys are heuristics and will hide real second errors.* Answer: only errors derived
   from the same failed binding/import/region share a key; measured by cascade rate and by a
   seeded two-mistake suite (two independent mistakes must give two errors).
   Design changed: the two-mistake suite is added to testing 2.2.
2. *A registry row per message slows adding errors.* Answer: one row is the price of every
   error having a case, a doc and a fix test; adding a row is a few lines.
3. *Generated `spec/diagnostics.md` loses hand-written explanation.* Answer: explanation text is
   a registry field.

## ir
1. *Structured IR blocks future optimizations (loop transforms, SSA-based CSE).* Answer: the
   needed optimizations work on structured IR; if one does not, a local SSA view can be built
   inside that pass without changing the IR.
2. *Interpreter on raw IR is too slow for the corpus agreement tier.* Answer: the interpreter
   runs on conformance cases (small inputs); corpus agreement uses engine vs C++. Spike-free:
   measured in today's suite.
3. *Factoring closures into switches may blow up code size for higher-order std code.*
   -> spike S-cpp-size.

## check
1. *Restructuring a 23k-line checker into layers while fixing 570 failing rows is two big
   changes at once.* Answer: strategy stage decides order; likely layering by moving files
   first (mechanical, no behaviour change), then fixes with the isolated harness.
2. *An isolated check harness duplicates conformance.* Answer: it is the same cases with a
   cheaper oracle (types at markers), run in milliseconds, so check work stops paying the
   whole pipeline.
3. *Per-item checking cannot express lambdas inferred from use sites.* Answer: lambdas are
   checked inside their item; contract 3's Open list names the remaining cases.

## ownership
1. *Summaries derived from bodies make ownership errors appear at callers when a callee body
   changes.* Answer: that is the language's meaning (inferred lends); the error names the
   callee's summary in a label.
2. *Treating generic params as possibly view-holding rejects valid std code.* -> measured by
   the 190 std diagnostics after R7; if it rejects valid code, a `Copy`/`NoView` bound is the
   fix (the `T: Copy` WIP branch).
3. *Two halves in two places is what we have today.* Answer: today both halves can reject; the
   design forbids `lower` from rejecting and tests it.

## syntax
1. *`Missing` nodes everywhere complicate every consumer.* Answer: typed accessors return the
   node; consumers that need text ask for it and get empty text.
2. *Generating the parser from a grammar file is a large project.* Answer: target is "tested
   against" first; generation only where cheap.
3. *Item boundaries by column 0 break with a future multi-line string.* Answer: the language
   has none; adding one requires changing this rule, recorded in the syntax design.

## backends
1. *Three backends triple the work for every new intrinsic.* Answer: one table row with three
   fns; the interpreter fn is the spec, the other two are tested against it.
2. *Engine within 3x of C++ may be unreachable without native code.* -> spike S-speed.
3. *Running sanitizers only nightly lets UB land for a day.* Answer: blocking runs C++ at `-O0`
   on a sample; UB found nightly is bisected to a commit by the nightly itself.

## std
1. *Requiring a cost line and a doc example on every public item slows std growth.* Answer:
   2,342 cost lines already exist; the check only fails new items without one.
2. *Folding `std-models` into `std/tests/` churns 1,000+ files.* Answer: moved by the runner
   change in one mechanical commit, not by hand.
3. *Clean-check gate blocks unrelated work while 190 diagnostics remain.* Answer: shrinking
   allowlist, never zero-or-fail.

## lsp
1. *Answering every request through api snapshots is slower than a dedicated LSP index.*
   Answer: the api is the memoized per-item query layer; an LSP cache would be a second copy of
   compiler answers (G3, `editor.same-answers`). If a budget misses, the query gets faster.
2. *Dropping methods (document links, on-type formatting, linked editing) loses parity.*
   Answer: no requirement or journey needs them; adding one later is an api call and a table row.
3. *Wasm is single-threaded, so cancellation cannot preempt a long query.* Answer: checks at
   every query boundary and engine step; the longest single query is one item's body. -> the
   db observability counters report the largest per-query cost so a pathological item shows.

## cli
1. *Testing commands as library calls misses argv, terminal and exit-code bugs.* Answer: a
   process-level smoke set stays; text is a rendering of the tested `Report`.
2. *One binary assembling every tool slows `loop.rebuild`.* Answer: tools are separate crates,
   only relinked; `loop.rebuild` measures exactly this edit -> link path nightly.
3. *Dropping `migrate` removes a promised command.* -> listed for Ryan at the design
   checkpoint (no users, no compatibility).

## fmt
1. *Leaving broken items verbatim means format-on-save does nothing mid-edit.* Answer: only the
   broken item is untouched; every other item formats. Guessing would move the user's text.
2. *A document-printer rewrite is churn.* Answer: only if today's rules fail the invariants;
   the invariants are measured first (design section 8).
3. *Two knobs contradict "one canonical layout".* Answer: the spec has exactly these two; no
   more are added.

## lint
1. *Rules over api facts force the api to grow to serve lint.* Answer: the needs table (api
   section 2) shows lint's facts are the editor's facts; none is lint-only.
2. *Recheck after every fix round makes `cpl fix` slow.* Answer: recheck is per item and
   incremental; budget 200 ms on 500 lines, measured.
3. *Std-specific rules as `@lint` need a rule language.* Answer: `@lint` already exists
   (`lint.library-declared`); rules needing control flow stay in Rust over api facts.

## stress
1. *Shrinking recorded choices breaks on user `@gen` with data-dependent draws.* Answer: a
   shrunk choice sequence that no longer generates a failing input is discarded (choice-sequence
   shrinking); validity holds by construction.
2. *Deterministic reports at any thread count waste work.* -> design changed: the report is the
   failing round with the lowest index among rounds run, so threads may stop early and the
   result is still deterministic once that index is fixed (stress invariant 1).
3. *Checker input models cannot express trees, permutations, distinct values.* Answer: the
   message names the constraint and suggests `@gen`; models grow from the corpus misses.

## trace
1. *Reverse stepping by re-execution needs determinism, including interactive peers.* Answer:
   recordings store all input bytes and peer replies; replay feeds them back.
2. *JSON lines are too large for 10^7 events.* -> budget added: bytes per event measured; a
   binary encoding replaces JSON lines only if the budget misses (viewer interface unchanged).
3. *Stable statement ids across edits are hard.* Answer: item-relative statement paths; a
   mismatch lists the changed items instead of guessing.

## web
1. *Embedding the std artifact makes the wasm bundle too large.* -> spike S-std-artifact.
2. *Static first paint needs precomputed outputs that go stale.* Answer: generated at site
   build from the same cases the runner checks.
3. *Generating TypeScript from Rust adds a toolchain.* Answer: an `xtask` generator over the
   one `Msg` enum; checked in CI by regenerating and diffing.

## distribution
1. *Byte-reproducible binaries on five targets are expensive.* Answer: per target, on tag and
   nightly only; never blocking.
2. *Supporting MSVC triples the portability matrix.* Answer: only judge profiles that use it.
3. *Config diagnostics belong to lint.* Answer: `config::load` is the one reader, so it owns its
   diagnostics; lint only reads levels.

## items
1. *Role conflicts make combining two libraries painful.* Answer: one `hiding` line; silent
   precedence would be worse and privileges import order.
2. *`solve` needs type unification, which the check design places in the checker.* -> design
   changed: type terms, unification and trait solving live in items (below check); check keeps
   bodies, facts and the input model (check design sections 1–2 updated).
3. *Artifacts keyed by compiler version are rebuilt on every compiler change.* Answer: rebuild
   is under 10 s at build time; dev builds use the on-disk cache keyed the same way.

## guardrails
1. *Too many guards slow the hook past 10 s.* Answer: the hook runs only file-local guards;
   measured and printed; over budget fails.
2. *Single-implementation scans by name are easy to evade.* Answer: they catch accidental
   duplication, which is the common case; deliberate evasion is out of scope for one owner.
3. *Ratchets without a way to loosen block legitimate changes.* Answer: loosening is allowed in
   a commit that says why (`Skipped:` convention); CI requires the reason line.

## testing
1. *The grid produces more suites than can run in 10 minutes.* Answer: tiers; blocking runs
   samples, nightly runs everything; budgets per suite.
2. *Corpus ratchets ratify today's numbers.* Answer: ratchets only tighten and start from
   measured values; the target is in the requirement.
3. *Mutation testing is slow and noisy.* Answer: nightly, sampled, reported, never blocking.
