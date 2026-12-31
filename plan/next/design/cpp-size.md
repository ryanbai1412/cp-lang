# C++ size: fitting every judge build in 32 KB (migration phase 3)

Status: reviewed (2026-12-30, main agent; changes below folded in). The printer-only half
(S0, S2–S4) is W8's early part and lands now; S1 and S5–S7 wait on W3/W7. Measured
numbers come from `target/debug/cpl-dev FILE --cpp` at `b751ee7776`. Numbers
marked *estimate* are projections from those measurements.

## 1. Goal and fixed constraints

- **Goal.** Every program that builds has judge C++ at or under 32 KB, and
  the playground and `cpl build` say so (decision 762: 32 KB is the hard
  limit, warn above 16 KB). It must not cost speed (zero-cost safety) or
  correctness (conformance parity under `--cxx`).
- **The emitter stays a printer.** `cpl-cpp` is Contract 7: "one C++ shape
  per node kind, and no decision of its own". Every *decision* about what to
  emit, such as dropping a branch or merging instances, belongs in IR, in
  `cpl-opt`, run through `pass`, with `ev!` events. `cpl-cpp` changes only
  *how* a node is printed.
- **No post-hoc text hacks.** No regex minifier over finished C++, and never
  truncation. The old pipeline's `compact.rs` / `fold.rs` re-tokenised the
  C++ text. This design does not port that mechanism. It ports the effect,
  at the layer that owns each decision.
- **Judge build = `--checks none`** (decision 299). Traps stay in the
  local/run build.
- **Repo rules:** no std names in stages (`arch.std-names`), stage purity,
  `arch.toml` edges unchanged, every step lands with its own test.

## 2. Where the bytes go today (measured)

| program | total | runtime preamble | fns (distinct) | trap-site bookkeeping | up-front local decls | indentation |
|---|---|---|---|---|---|---|
| `print(1)` | 44.1 KB | 28.6 KB | 26 (20) | 2.4 KB | 1.5 KB | 2.8 KB |
| hero/input.cp (read, sum, print) | 71.2 KB | 30.3 KB | 69 (47) | 6.1 KB | 5.1 KB | 7.7 KB |
| lib/segtree.cp | 145.6 KB | 33.4 KB | 168 (87) | 18.6 KB | 16.2 KB | 22.4 KB |
| lib/dijkstra.cp | 137.0 KB | 37.2 KB | 173 (75) | 17.8 KB | 12.6 KB | 20.0 KB |

Other landing programs: grid 68.6 KB, optional 70.2 KB, prefix 85.8 KB,
dsu 87.2 KB, mod 90.1 KB; corpus cf1083e 122.4 KB. For comparison, the old
pipeline fit 751 of 753 corpus programs under 32 KB (perf PLAN, criterion 1)
before it was deleted in `e0ff40be7d`.

Root causes:

1. **The whole runtime is printed unconditionally** (`runtime()` in
   `cpl-cpp/src/lib.rs`: includes, trap glue, host-stack tables, the full
   fault table, every `cpl_k_*` checked op, rand, input, thunks, and the
   `GLUE_RAW` templates). In input.cp, about half of the preamble is never
   referenced by name (crude reachability, about 15 of 30 KB).
2. **The C++ is built at `Checks::CHECKED`** (`cpl-api/src/workspace.rs`):
   every call saves and restores `cpl_at` for trap lines, and every checked
   op is a `cpl_k_*` call.
3. **Every std instance is a separate function, and none are inlined or
   merged.** segtree has 168 fns from 87 names (`at` x18, `read` x11, `get`
   x9). Many are one-line forwarders.
4. **The body shape is verbose:** all locals declared up front, a
   `cpl_exit` drop lambda, and `cpl_drop` calls even for trivially
   droppable types, `__builtin_unreachable()` tails, `std::exchange` moves,
   a prototype for every function, and `// name` comments.
5. **The output is pretty-printed:** 4-space indentation, long generated
   names (`cpl_*`, `l12`, `S14`).

## 3. Design: four layers, each in the crate that owns the decision

### L0. Judge build profile (core session, after W3)

- No product surface prints C++ yet: the only C++ is the driver's `Compiled::cpp()` (used by
  `cpl-dev`, the harness, `--cxx` cases) and the playground's `cpl/build`. L0 is the facade's
  `emit_cpp(profile) -> CppFile` (Contract 9) on a judge build key at `Checks::NONE`, which
  the core session wires once W3 moves checks out of keys. `JudgeProfile` (Contract 7) carries
  the size limit and warn line; style follows from `size_limit`. No parallel `CppBuild`.
- Gate (A5): every `--cxx` case also compiles and runs at `NONE` against its traps-off output
  (decision 299), so the submitted artifact is what conformance tests.
- Done now: `cpl_judge::HARD_BYTES` is 32 KB, `warn_at` half the limit (decision 762).

### L1. IR reduction, split by what a decision reads (after W7)

- **Instance-local** (constant branches, asserts under `NONE`, trivial forwarders, inlined only
  when the IR never grows): `cpl-opt` passes through `pass`, with `ev!` events.
- **Whole-program** (prune by call facts such as "every caller passes `None`", dead fns from
  `main`, instance merging): a judge-only `size(job)` stage after per-instance optimisation
  (Contract 6: "merging copies for size reads every instance, so it runs last and only for
  `emit_cpp`"). It never feeds the run path's keys. Merging is `merge_instances` (`fold` is
  taken by constant folding).

### L2. Printer shape (`cpl-cpp`, mechanical)

1. **Runtime on demand (done in this commit series).** The runtime text is cut into its
   top-level items (`glue.rs`); an item is printed when the program's C++, or a printed item,
   names what it defines; includes and `#if` groups always. The needs are the words a
   fragment names, so they travel with the fragment (A3) and no hand-kept deps table can
   drift. Measured: `print(1)` 44.1 → 28.5 KB, hero/input 71.2 → 60.5 KB.
   Earlier idea, superseded: **a glue table.** `runtime()` and `values::glue` become a
   static table `GLUE: &[Glue { id, deps: &[id], text }]` (plus the
   generated pieces: host tables, fault rows, the per-type
   `cpl_clone`/`cpl_drop`). Each node-kind printer records the glue ids it
   uses into a `Needs` set while printing. `emit` prints the bodies first
   into a buffer, then the transitive closure of `Needs` in table order,
   then the bodies. Includes become glue items too, so `<pthread.h>` and
   friends come only with what needs them. This is still "one shape per
   node kind": the needs are part of the shape. A unit test checks that
   every glue id is reachable from at least one shape, so the table has no
   dead rows.
2. **Leaner bodies:**
   - Same-type locals share one declaration (`S14 l2{}, l3{};`). Locals
     stay declared up front, because `goto` labels must not jump over an
     initialisation.
   - No `cpl_exit`/`cpl_drop` for types `Program::holds`/`plain` says hold nothing
     (Contract 7: no backend keeps its own ownership bit).
   - A `return` tail with no `__builtin_unreachable()` after it.
   - `cpl_ret`/`cpl_code` and locals only when the body names them.
   - Prototypes stay in instance-key order (fragment bytes stable when callees reorder).
3. **Fault rows by index:** under checks other than `NONE`, only the
   referenced rows of `cpl_faults` are printed.

### L3. Compact style (`cpl-cpp` writer)

- Fragments are printed as token streams with stable symbolic names; one instance's text
  depends only on that instance and the type names it uses (no global counters, no
  use-count naming inside a fragment).
- Assembly is the one global step: which glue to print, the renaming to short names
  (by use count, avoiding keywords and include names) over the token streams, and the style.
  `Readable` and `Compact` come from the same tokens, so choosing costs one flag.
- Judge C++ is always compact; `Readable` is for debugging (`cpl-dev --cpp`). The CP Lang
  source heads every judge file and is never dropped: judges forbid obfuscated code, and the
  source is what shows it is not (decision 804, replacing 271).
- Test: a differential — readable and compact C++ of every `--cxx` case give the same output.

## 4. Order, with expected effect

| step | layer | expected effect (*estimate*) | risk |
|---|---|---|---|
| S0 | `cpl-dev --cpp-sizes` + a ratchet suite counting programs over 32 and 16 KB | none; it is the gate | low |
| S1 (core, after W3) | L0 judge build at `Checks::NONE`, `--cxx` at NONE as gate | about 2.4-18.6 KB of site bookkeeping, plus the fault table and checked ops | low: the run build is unchanged; `--cxx` cases at both checks |
| S2 | L2.1 glue table and reachability | about half the preamble: 14-18 KB | low; mechanical |
| S3 | L2.2 leaner bodies | about 10-20% of bodies | low/medium (drop semantics) |
| S4 | L3 compact writer | indentation 2.8-22 KB, plus names and spaces (old pipeline: about 35-45%) | medium (name clashes) |
| S5 (after W7) | `size(job)`: prune by call facts, dead fns | program-dependent | medium; it is an IR pass |
| S6 (after W7) | `cpl-opt`: instance-local inlining | segtree/dijkstra: `at`/`get`/`read` forwarders | medium; perf bench |
| S7 (after W7) | `size(job)`: `merge_instances` | library-heavy generics (Mod, NTT) | high; do last, only if still over |

*Estimate* after S1-S4: `print(1)` about 12-16 KB and input.cp about 20-25
KB, both under 32 KB. segtree/dijkstra land around 50-65 KB, still over,
so S5-S7 are required for library-heavy programs. Measure again after S4
before committing to S6/S7.

## 5. Verification

1. **Correctness:** every step runs `cargo xtask cases --cxx` (the whole
   C++ front) at both the run checks and `Checks::NONE`, plus
   `cpl-cpp`/`cpl-opt` unit tests. A new conformance case per pass pins
   its behaviour (for example a pruned branch whose deleted fn would not
   compile).
2. **Size ratchet:** a suite in `tests/suites.toml` runs the breakdown over
   `web/content/landing/**.cp` and the corpus (with `bench/sizes.py`
   re-pointed at `cpl-dev`). It fails when the count of programs over 32 KB or over 16 KB grows
   (counts over the line, not per-program percentages, which flake on unrelated std edits). The today-numbers in
   `plan/domains/perf/metrics.toml` are updated per step.
3. **Speed:** `bench/` p50 unchanged for S3/S6/S7, because inlining and
   templates must not slow hot loops.
4. **Playground:** the `cpl/build` reply carries `bytes`, `limit` and
   `warn` from `cpl_judge`, so the UI has no copy of the constant.

## 6. Non-goals

- No language, checker or spec changes.
- No text-level minifier over finished C++, and no truncation.
- No change to the run/engine build.

## 7. Review answers (2026-12-30)

- Q1: always compact; the source header always stays (decision 804). Q2: merging in `size(job)`, last.
- Q3: the source header always stays and counts toward the limit. Q4: inlining rule is "never grows the IR".
