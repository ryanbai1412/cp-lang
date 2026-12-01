# Design: backends (interpreter, engine, C++), judges

Status: design draft, written blind (research/backends.md read; prior designs not); section 8
compares with contract 07 and code.
Requirements owned: `engine.agree`, `engine.local-speed`, `engine.trap-in-source-terms`,
`engine.no-cxx-needed`, `cpp.deterministic`, `cpp.portable`, `cpp.speed` (with opt), `cpp.size`
(with link/opt), `build.debug-release-agree`, `debug.replay-overhead`.

## 1. Three siblings, one meaning

| Backend | Input | Purpose | Written from |
|---|---|---|---|
| interpreter | raw IR | oracle: the spec's meaning, slow and obvious | the spec, independent of `ops` |
| engine | optimized IR | `cpl run` without a C++ compiler; trace and replay; wasm | `ops` table |
| C++ printer | optimized IR | submission | `ops` table, prints, decides nothing |

- One observable result type: `Outcome { stdout, events, trap: Option<Trap>, counters }`.
  `Trap { kind, at: SourceId, call_stack, locals }` names source terms only.
- Agreement (O2) compares all three on output, trap kind and trap place.

## 2. Engine

- Register machine over flat word memory with a counted heap; compiled from IR per instance,
  cached per instance (db design) so `cpl run` after an edit recompiles one function.
- Events through a sink trait (trace, DAP, profile, cover); no sink = no cost beyond a branch
  per event site; recording overhead <= 3x (`debug.replay-overhead`).
- Limits (time, memory, stack, steps) checked deterministically by counters, so tests do not
  depend on wall clock.
- Budget: within 3x of `-O2` C++ on the corpus p95 (`engine.local-speed`; target from the
  requirement).

## 3. C++ printer

- Prints one self-contained file: only reachable instances and the helpers they use; C++17,
  no non-standard extensions unless the judge profile allows; deterministic (same IR, same
  bytes); readable (names from source, one statement per IR statement).
- Checks print as explicit `if (...) trap(...)` calls with the source place; release builds keep
  them unless proven (debug/release agree: same checks, same traps).
- Size and speed are not decided here (IR design); the printer is measured on bytes per IR node.

## 4. Judges

- Judge profiles as data (compiler, flags, standard, stack, source limit). `cpp.portable`:
  nightly builds every corpus program with every profile's compiler; blocking runs one gcc at
  `-O0` for agreement.
- Sanitizers (ASan/UBSan) run nightly on the corpus, not on every case (measured 28.5 s vs
  1.6 s at `-O0` for the largest case).

## 5. Tests

- O2 agreement on every case (blocking: interpreter vs engine on all, C++ at `-O0` on a sample;
  nightly: C++ on all, two compilers, sanitizers, `-O2`).
- O7 engine op counts and O6 C++ byte ratchets per corpus program.
- O8 speed vs hand-written C++ nightly (`bench/` retargeted to the new pipeline).
- `ops` table: each intrinsic has interpreter, engine and C++ cases on its edge values
  (overflow ends, zero, negatives).

## 6. Alternatives

| Option | Verdict |
|---|---|
| Engine = interpreter with optimizations (one implementation) | loses the independent oracle; rejected |
| C++ printer with its own lowering decisions | duplicates opt; makes size bugs untraceable; rejected |
| JIT / native code for the engine | complexity, no wasm; rejected |

## 7. Spikes

S-cpp-size (where 53 KB median comes from); S-speed (first new-pipeline C++ speed numbers on
the corpus, needed before any `cpp.speed` decision).

## 8. Differences from prior designs and code

Compared after drafting with contract 07, `handbook/design/next/events.md` and the crates
(research/backends.md).

| Prior | This draft before comparison | Decision |
|---|---|---|
| `Outcome = Finished { output, exit, used } \| Failed { check, at, origin, message, output_so_far } \| Limit { which, at, estimated } \| Stalled \| CompilerBug` | `Outcome { stdout, events, trap, counters }` | adopt prior: limits, interactive stalls and compiler bugs are distinct outcomes |
| `Backend::run(&Program, RunInput, &mut dyn Sink)`; program immutable and shared across threads; a run owns all its state | sink trait, per-instance cache | adopt; stress and tests run many inputs on one program |
| `Intrinsic { id, signature, effects, cost, result_facts, model, engine, cpp }`: one row is the only meeting point outside the IR | `ops` table plus independent interpreter | adopt the single row, keeping `model` written from the spec (the oracle stays independent of `engine`/`cpp` in the same row) |
| Machine-code backend compiled from engine bytecode for desktop `cpl run` | JIT rejected | defer: build only if spike S-speed shows the engine misses `engine.local-speed`; it is the documented fallback |
| Checked build: a failed check gives the same check and source place in every backend. Release: a failed check has the spec's result | release keeps checks | adopt prior (spec governs); `build.debug-release-agree` means agreement whenever no check fails |
| `Entry::Call` (a fn as the entry), interactive peers as a second run, judge compiler per profile, native-only programs (graders, `@cpp` bodies) | not covered | adopt; native-only programs run C++ only and are excluded from engine agreement by a header, counted |
| `JudgeProfile { compiler, flags, limits, kept_checks, size_limit, grader_widths, float_rules }` | judge profile as data | adopt fields |
| Events keyed by source identity; counters with a hard zero | events through a sink | adopt |
| No tier split for sanitizers or compilers; no size/speed measurement plan | present | keep mine |
