# Research: interpreter, engine, C++, judge profiles

## Owes

- `cpp.speed` (p95 runtime <= 1.1x hand-written C++), `cpp.size` (emitted file < 64 KB),
  `cpp.deterministic`, `cpp.portable` (judge profiles), `engine.local-speed`, `engine.agree`
  (one meaning per op), `engine.trap-in-source-terms`, `engine.no-cxx-needed`,
  `build.debug-release-agree`.

## Today

| Crate | Lines | Tests | Role (crate doc) |
|---|---|---|---|
| `cpl-next-interp` | 1,264 | 3 | reference interpreter over raw-instance and canonical IR; scalar ops written from the spec, not from `ops` |
| `cpl-next-engine` | 4,695 | 13 | fast engine over optimized IR: registers, flat word memory, counted heap; runs its own code verifier (`exec.rs:180`) |
| `cpl-next-cpp` | 1,589 | 3 | C++ printer over canonical IR, "no decision of its own" |
| `cpl-next-ops` | 615 (+ `rules.rs` 378) | 0 | the intrinsic table; std declares 53 `@intrinsic` fns |
| `cpl-judge` | 1,381 | — | judge profiles: compiler, flags, platform, stack, source limit; `// judge:`, `cp.toml`, `--judge` |

- Agreement: `crates/cpl-next/tests/programs.rs` runs every case on interpreter and engine and
  compares output, events and trap; the C++ stage is built with
  `-std=c++17 -O1 -g -fsanitize=address,undefined` (`programs.rs:46 CXX_FLAGS`) and compared
  too. C++ is built only with `CPL_NEXT_CXX=1` (CI sets it).
- Old backends for contrast: `cpl-codegen` 55.2k, `cpl-interp` 46.0k lines.

## Measured

- **Emitted C++ size (new pipeline)**: 29 passing cases sampled every 150th row of
  `tests/status.tsv` (`cpl-next <case> --cpp | wc -c`): median 52.6 KB, p90 90.1 KB, max
  151.5 KB; `std-models/ntt-transforms.cp` emits 218.4 KB. The 64 KB limit is broken by a
  large share of ordinary cases. The old pipeline's largest over 670 ports was 33.6 KB
  (research/perf/corpus-p95-report.md).
- **C++ compile cost per case** (`ntt-transforms`, 218 KB): 28.5 s with the suite's ASan/UBSan
  flags, 3.7 s at `-O2`, 1.6 s at `-O0`. The C++ stage of the conformance suite is therefore
  the dominant cost of a full run.
- **Runtime vs hand-written C++**: the only measurement is on the old pipeline (`cpl` 0.2.2,
  2026-11-24): 343 ports, p95 2.61x, 125 of 322 timed ports at or over 1.1x: **not met**
  (corpus-p95-report.md). `bench/*.py` all drive the old `cpl` binary; nothing measures
  cpl-next's C++ or engine speed.

## Defects

1. Emitted size far over budget; likely whole-std emission or unpruned instances (to verify by
   reading the emitter's root set).
2. No new-pipeline performance numbers at all; `perf.*` requirements have no live evidence.
3. Sanitizer build on every case makes the C++ stage slow; sanitizers belong nightly or on a
   sample, with `-O0` for agreement.
4. `ops` has no tests of its own; the interpreter's independent `model` is the oracle.

## Decisions

- Independent reference interpreter as oracle (decision 731 for floats): holds.
- C++ printer makes no decisions: holds; size and speed must be won in opt/link.
- Judge profiles as data: holds.

## Questions for design

1. Emit only reachable instances and inline-able std; set a per-case size counter in CI.
2. Agreement build flags: `-O0` in blocking CI, ASan/UBSan nightly; is that enough to catch UB
   in emitted code?
3. Port `corpus_p95_bench` to the new pipeline before or after old-pipeline deletion (it is the
   only `cpp.speed` evidence).
4. Engine speed target and benchmark set (none defined).
