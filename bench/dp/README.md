# `std.dp` against matched C++

## Per-bit superset SOS

Run this pair separately. Both programs build one count row and run one
superset SOS per bit, then run the subset DP. Keep the lazy map, subset
indexing and `sos(mut narr, Sup)` in the CP Lang version so compiler
changes can be measured against the same direct C++.

```sh
python3 bench/dp/per_bit_sos.py          # k = 12, quick feedback
python3 bench/dp/per_bit_sos.py --k 20   # full case
```

The runner builds the checkout's readable release C++ with `cargo xtask run`.
To measure a Playground export instead, add `--cpp submission.cpp`.
Both sides use `g++ -std=c++17 -O2`. The runner alternates execution order,
checks every answer and reports median wall time including input. A run
exceeding 20 seconds stops the comparison with a nonzero exit.

Both inputs use 200,000 pairs from seed 1412. The quick input keeps the
low 12 bits of each 20-bit mask. The expected answers are 2064077 and
3662993 respectively. At k = 20 the 209,715,200 SOS updates should each
read a single cell. Watch for an entire 8 MiB row copied on each read.

## DP entry points

Each `NAME.cp` calls one DP entry point; `NAME_matched.cpp` is the
same algorithm written the way a contestant writes it in C++ (same tree
layout, same loop order, the cost inlined). `gen.py` writes the inputs.
`interval_l` and `interval_n` are the `atcoder_dp_l` and `atcoder_dp_n`
ports at `gen.py --max` against their accepted C++ (median of 15 below).

```sh
bash bench/dp/run.sh
```

`run.sh` builds every pair, asserts equal outputs, and prints each ratio
and their p50 and max. `slope` is the `cf2084g2` port (`std.slope.Concave`)
at n = 5e5 against the original's lazy slope treap, rewritten from C++23
to C++17 in `slope_matched.cpp`.

Best of 5 wall-clock runs, g++ 11 `-O2`, equal outputs on every pair:

| bench | what | C++ | CP Lang | ratio | peak RSS C++ / CP |
|---|---|---|---|---|---|
| `frog3` | `LiChao<Line, Int>`, 2e5 lines and queries | 0.031 s | 0.028 s | 0.91x | 5.5 / 8.8 MB |
| `dnc` | 20 `dnc_layer`s, n = 2e5 | 0.194 s | 0.143 s | 0.74x | 16.0 / 14.8 MB |
| `knuth` | `knuth`, n = 3000 | 0.156 s | 0.174 s | 1.11x | 109 / 109 MB |
| `mono` | `std.window.MonoDeque` window min, n = 5e6 | 0.325 s | 0.329 s | 1.01x | 3.6 / 107 MB |
| `monge` | `monge_path`, n = 1e6, `(pre[i] - pre[j])^2 + c` | 0.085 s | 0.070 s | 0.82x | |
| `aliens` | `aliens` over an O(n) penalized DP, n = 1e6, k = 5000 | 0.132 s | 0.090 s | 0.68x | |
| `slope` | `std.slope.Concave`, `cf2084g2` at n = 5e5 | 0.096 s | 0.119 s | 1.24x | |
| `interval_l` | `[I.ranges]Int` by `drop`/`drop_last`, `atcoder_dp_l` at n = 3000 | 0.044 s | 0.041 s | 0.93x | |
| `interval_n` | `[I.ranges]Int` by `splits`, `atcoder_dp_n` at n = 400 | 0.0099 s | 0.0132 s | 1.34x | |

`run.sh` on the seven: p50 0.85x (target 1.1x), max 1.20x (target 1.5x; 1.1x once tuned).
The first four rows are the older measurements; `run.sh` gives frog3
0.87x, dnc 0.66x, knuth 1.11x, mono 0.38x.

`slope` was 1.71x. Three changes bring it to 1.37x: `LazyTreap` reads
(`take`, `to_list`) carry pending tags instead of pushing them, so
`max_convolve` no longer copies its argument (1.62x); the port reserves
its slope treap, as the C++ reserves its node pool; and the C++ marks
short non-recursive fns `inline`, so `put`, `push_tag` and `sz_of` fold
into `ins` and `split_val` as the C++'s member functions do (1.37x).
Two more bring it to 1.24x: 48-byte nodes with `0..2^31` sizes and
priorities (decision 122, 1.35x), and `down(i)` pushing the tag it reads
instead of handing a copied tag to an out-of-line `push_tag`.

`knuth` was 1.24x with its split table held as 8-byte `Int`s where C++
uses `int`; the table is now `0..2^31` (4 bytes), which matches the C++
memory and brings it to 1.11x. `mono`'s
memory is the whole input held as a string plus the array it is read
into; the C++ streams its input, so its memory is not matched. The C++
side reads with `scanf`, the CP side with its own buffered reader.
