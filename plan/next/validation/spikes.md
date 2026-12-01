# Stage 4: spikes

Throwaway measurements of load-bearing assumptions. Scripts live outside the repo
(a scratch directory); results and commands are recorded here. Binary:
`target/release/cpl-next` built 2026-12-01.

## S-cpp-size: where emitted C++ bytes go

Command: `cpl-next FILE --cpp`, attributed by the `// <fn name>` comment before each emitted fn.

| Program | Total | Fixed prelude (runtime, includes, host stack tables) | Largest pieces |
|---|---|---|---|
| `print(1)` | 39.7 KB | 26.4 KB (66%) | 19 fns for printing (`write_to` 2.3 KB, `write_all` 1.5 KB, `reserve`, `push`, `str_of`) |
| `std-models/ntt-transforms.cp` | 218.4 KB | 34.0 KB | `main` 61.5 KB, `fwht` 16.4 KB, `ranked` 16.4 KB, `put_piece` 11.0 KB |

Overheads in ntt: indentation 59.7 KB (27%), call-site line save/restore
`{ int cpl_was = cpl_at; … cpl_at = cpl_was; }` 855 times, 17.6 KB (8%).

Conclusions: the 64 KB budget is reachable without new optimizations for ordinary programs:
(1) emit only the prelude pieces the program uses (26 KB fixed today vs the old pipeline's
whole files at most 33.6 KB); (2) indent with one space or tabs per level, or not at all in
judge builds; (3) save the line once per fn, not per call. ntt's 61 KB `main` needs a
per-instance look (inlined generator chains), owned by `ir.md` (opt) and `backends.md`.

## S-body-cost and S-std-artifact: where `--check` time goes

| File | `--check` |
|---|---|
| empty file | 0.74 s |
| `print(1)` | 0.76 s |
| 1,008-line `core-13/build-over-32kb-fails-on-every-judge.cp` | 3.98 s |

`perf` on the empty file: the time is std declaration loading (`decls::layer`, `Decls::live`,
`domain_params`, `read_module`, syntax tree walks and `Arc<NodeData>` drops). On the 1,008-line
file: `front::parse` 24%, `Arc<NodeData>` drop 7%, drop of `Vec<Arc<Fn>>` 5%, SipHash on
`ItemId` 4.7%, `Db::fetch` lookups about 10% together. The checker proper is a small share.

Conclusions: (1) a persisted std artifact removes the 0.74 s floor (S-std-artifact holds in
principle; serialization size and load time still to measure); (2) per-file cost is dominated
by parsing and tree teardown, not type checking: a cheaper tree (no per-node `Arc`, skip drop
at exit), FxHash for ids, and per-item parsing reach the editor budget before any checker
work; (3) S-body-cost per item is not yet isolated: needs a query-timing counter (`db.md`
section 6 observability), which is itself a design requirement confirmed here.

## S-speed: new-pipeline C++ runtime vs the original C++

Running `bench/corpus_p95_bench.py` against `cpl-next --cpp` through a shim (`build SRC -o OUT`)
over 969 candidate ports. Found on the way: the harness itself is broken (`label` shadowed by a
loop variable, `UnboundLocalError` on every port; imports `max_n_audit`, which no longer
exists). Result pending.
