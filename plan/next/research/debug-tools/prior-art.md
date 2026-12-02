# Debugging tools: prior art (read from sources, 2026-12-01)


## rustc (rustc-dev-guide: tracing, compiler-debugging, mir/debugging, diagnostics)
- `tracing` everywhere: `debug!`/`trace!`; `RUSTC_LOG` filter syntax from tracing-subscriber.
- Env knobs: `RUSTC_LOG_COLOR`, `_ENTRY_EXIT` (span enter/exit), `_THREAD_IDS`, `_BACKTRACE`
  (backtrace when a trace with a matching target fires), `_LINES` (indent by depth),
  `_FORMAT_JSON` (unstable format), `_OUTPUT_TARGET` (file).
- `#[instrument(level = "debug", skip(self))]` on fns: `RUSTC_LOG=[foo]` logs calls, args and
  everything until return; combine with module: `rustc_borrowck[do_mir_borrowck]`; filter by
  argument regex: `[do_mir_borrowck{id=.*from_utf8_unchecked.*}]`.
- Every query is a span automatically: `RUSTC_LOG=[typeck{key=.*name.*}]` logs typeck of one
  item. Lesson: function/query-level filters beat module filters ("too verbose and too
  unstructured").
- `-Z track-diagnostics`: prints "created at compiler/<file>:<line>:<col>" under each error.
- `-Z treat-err-as-bug=n`: panic at the n-th error for a backtrace.
- `-Z dump-mir=<filter>` (+ `-Z dump-mir-dataflow`, graphviz) per pass; `-Z verbose-internals`.
- NLL/Polonius: borrowck input facts dumped as relations (loans, regions, invalidations) so an
  independent engine can recompute the result.

## Go (`cmd/compile/internal/ssa/README.md`)
- `GOSSAFUNC=Foo go build` writes `ssa.html`: Foo after every SSA pass side by side.
- Package-qualified names; `GOSSAFUNC="Foo:pass1,pass2"` dumps chosen passes to stdout;
  `Foo+` adds text dumps. The `check` pass verifies SSA invariants between passes.

## LLVM (Programmer's Manual, OptBisect, llvm-reduce)
- `LLVM_DEBUG(...)` / `LDBG()` with `DEBUG_TYPE` per file; `-debug` / `-debug-only=foo`; the
  macro bodies are compiled out of non-asserts builds (zero cost in release).
- `STATISTIC` counters per pass, `-stats`.
- `-opt-bisect-limit=N` disables passes after the N-th: bisect a miscompile to one pass run.
- `-print-after-all`, `-print-before=<pass>`, `-filter-print-funcs=f`.
- `llvm-reduce` / C-Reduce: shrink a test case while an "interestingness" script still passes.

## GHC (users guide, debugging)
- One `-ddump-<pass>` flag per pass (`-ddump-tc-trace`, `-ddump-simpl`), `-ddump-to-file`;
  `-dcore-lint` checks Core invariants between passes.

## Miri (README)
- Interpreter detecting UB: out-of-bounds, use-after-free, invalid values, data races, Stacked
  Borrows / Tree Borrows aliasing violations, leaks. `MIRIFLAGS`; `-Zmiri-many-seeds` tries
  seeds 0..64 for nondeterminism. Finds unsoundness in accepted code by running it: the model
  for our dynamic ownership oracle.

## Lessons for CP Lang
1. Filters must be by function/query/item, not only module (rustc's experience).
2. Logs are tied to queries: a query span carries its key, so one item can be traced.
3. Errors must say where they were created (track-diagnostics) and be able to stop there
   (treat-err-as-bug).
4. Per-function, per-pass dumps (GOSSAFUNC, print-after + filter-print-funcs) with invariant
   checks between passes (Go `check`, GHC core-lint, our IR verifier).
5. Bisection over passes (opt-bisect-limit) and automatic reduction are standard.
6. Analysis facts as data enable an independent re-check (Polonius) - and a dynamic checker
   (Miri) catches what static facts miss.
7. Debug code is compiled out or behind one branch when off.
