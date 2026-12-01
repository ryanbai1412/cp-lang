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

## tools
1. *Forbidding tool-to-tool dependencies duplicates shared helpers.* Answer: shared helpers move
   to the api or a plain-data crate; duplication is caught by G3.
2. *Testing tools through libraries misses binary-level bugs (args, exit codes, stdio).*
   Answer: a few process-level smoke tests per tool remain.
3. *Rebuilding `cpl-cli` (44.6k lines, 586 tests) is the riskiest port.* -> stage 5 decides per
   test file what is product behaviour; stage 6 decides port vs rewrite.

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
