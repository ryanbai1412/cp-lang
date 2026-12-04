# Arrays and key runs: a `[D]T` holds all of `D`

Status: rev 1 (2026-12-04), awaiting Ryan's choice of option A (recommended) or B (§4).
Owners: `std` (`std/list.cp`, `std/seq.cp`, `std/strings.cp`), `cpl-check` (`domain.rs` key runs,
`view.rs` views), spec chapters 4b, 7 and 9. Serves: principles "Types carry the proofs" and
"Zero-cost safety"; R09.3.1; R04b.1.5-1.7; R07.4.17. Evidence: research session 80fca8de
(instrumented `view_as`, `indexed_arg`, `array_read` over all 6,181 cases, 869 corpus ports and
every std body; full-domain prototype in branch `devin/exp-array-full`, not pushed).

## 1. Problem

The spec promises two things one representation cannot both keep:

- **R09.3.1:** `a[i]` with `i: D` on `[D]T` needs no check in any build: "the type is the proof".
- **R04b.1.5, R04b.1.7, R07.4.17:** a `[K]T` may cover just a run of keys: `[r]T` for a range
  `r`, `[s.keys]x` over a slice's keys, `t.rekey(r)`, and a lent window `a[l..r]` stored or
  returned as `[D]T`.

So `std/list.cp`'s `Array<D, T>` is `{buf, lo, hi}`, and `Array.get` and `Array.swap` always run
`check_key(lo <= i.ord and i.ord < hi)`. The proof R09.3.1 promises does not exist.

Measured at 99e6f9263:

| Fact | Number |
|---|---|
| Key-check cost, checked build, DP over a `[N]T` parameter (`dp.cp`, n = 1e6) | 18% (0.677 → 0.556 s) |
| The same, on corpus ports `noi06p3`, `cf2101d`, `ccc18s2`, `fixed_arrays/abstract` | 0-2% |
| `rekey` cases that wrong-trap today (`[1, 2, 3].rekey(5..8)` then `k[6]` traps R0101) | 6 |
| The same 6 with the key check removed | out-of-storage reads (`internal: a cell outside its storage`) |

`rekey` is wrong because it builds `Array(buf, 0, 3)` for keys `5..8`, and `get` reads
`buf[i.ord]`: the representation has no base, so a run not starting at 0 has nowhere to live.
`[r]T` for `r = 10^9..10^9+5` has the same fault (its buffer would be addressed up to 10^9+5).
Release builds already drop the key check (`bounds: off`, 1208b13d8), so these reads are
undefined behaviour in a judge build today, not only wrong traps.

The fix ownership.md 3c names ("a key check on an `Array` whose kind is `Owned` keeps the static
domain bound, `own::lower` knows the kind") is not built: `Intr::CheckKey` appears only in the
op table, census and evaluators; `own::lower` handles views, moves and drops. It could not help
anyway: a `[D]T` parameter is lent, never `Owned` (the 18% case), and a clone of a window is an
owned `Array` with `lo > 0`.

## 2. Who builds a `[D]T` that is not all of `D` (research A)

| Path | Cases | Corpus ports | Std bodies |
|---|---|---|---|
| A lent `Slice<[D]T>` stored or returned as `[D]T` (`Coercion::View`) | 13 (4 are `mut` slices, unbuilt today) | 1 (`cf2261d2`: `scan(diff[0..n], ^)`) | 0 |
| A slice argument viewed as a read-only `[K]T` parameter | 2 | 0 | 0 |
| A lent `List` view with `lo > 0` read as `[D]T` | 4 | 0 | 0 |
| `Array.window` called directly | 3 (tests of the impl itself) | 0 | 0 |
| `rekey`, or a table keyed like a slice (`[s.keys]`, `z_function(s[l..])`) | 6 (all wrong-trap) | 0 | 4 (`std/strings.cp` 438, 457, 594, 602) |
| `unwrap`/`clone` of a window keeping `lo`/`hi` | 0 | 0 | 2 definitions |

Fields, `?S` and container elements holding a window (`ws.push(a[l..r])`), `needs_array` at a
call site and the owned list coercion with `lo > 0` had 0 hits. Separately, by text: `.keys]`
appears in 19 cases and 3 ports, `rekey` in 12 cases and 0 ports, and an `Int`-run array
(`[0..n]T`, `[0..=n]T`) in 37 cases and 245 of 1108 ports, where a check is real (an `Int` proves
nothing about `0..=n`) and stays.

## 3. Requirements

1. A `[D]T` for a finite domain `D` (declared, `Index`, `Char`, `Cut<D>`) holds every key of `D`.
   Indexing it emits no key check in any build, and its layout is one word, the buffer.
2. A table over a run of keys keeps its keys (R04b.1.4-1.7): `[0..=n]Int`, `[s.keys]x`,
   `z_function(s[l..])` keyed by `l..`, `t.rekey(r)` in O(1), for any start, `10^9` included.
3. Indexing a run is a `bounds` check (checked build: trap R0101 with key and run; release:
   unchecked, as a `List` index, R09.3.2), proved away by range facts.
4. Generic code reads whole arrays, runs and windows alike through `S: Indexed<K, T>` (R07.5.11),
   with no copy (`std.views-never-copy`) and no extra check on a whole array.
5. No compiler stage names a container: the split lives in std types and roles.
6. No status row worsens except through a dated debt row; every source change a user must make
   gets a diagnostic with a fix.

## 4. Options

### A (recommended): two types, split by what the keys are

- **`Array<D, T>` = `{buf}`, whole, for a finite `D`.** `get`, `set` and `swap` lose `check_key`;
  `filled`, `collect` into `[D]T`, `D.mask` and the owned list coercion (asserting `D.fills`)
  build it. `impl Window for Array` is deleted.
- **`Run<K, T>` = `{buf, base, lo, hi}`, a table valid on keys `lo..hi` of `K`.** `get` reads
  `buf[i.ord - base]` after `check_key(lo <= i.ord < hi)`. It is what `[r]T` builds for an `Int`
  range (`[0..=n]Int`), what `[s.keys]x` builds when `s.keys` is a run of a finite domain, what
  `rekey` returns (same `buf`, new `base`: O(1) as R04b.1.7 says), and what std's keyed-like-input
  results return (`z_function`, `prefix_function`: 5 signatures, `-> [K]Int` becomes
  `-> Run<K, Int>`, printed `[s.keys]Int`). `[K]T` for an open `K` (`Int`) means `Run<K, T>`, so
  `fn f(a: [Int]Int)` and the 245 `Int`-run ports keep their source and their check.
- **A window of an array is `Slice<[D]T>`, never `[D]T`.** `Coercion::View` keeps every target
  except a whole `[D]T`. A function that returns or stores a window says
  `-> lends Slice<[V]Int>` (7 cases, the prototype prints the same answers), and a function that
  reads a window or a whole array takes `S: Indexed<D, T>`, as `first_of` already can (4 cases).
  E0302 on `[D]T` from a slice gets a fix that rewrites the annotation to `Slice<[D]T>`, or the
  parameter to `S: Indexed<D, T>`.
- **`self: [D]T` std fns that must read windows** (`scan` in `cf2261d2`, and every such fn found
  by an audit of `std/seq.cp`) take `S: Indexed<D, T>` instead. Read-only `[K]T` parameters are
  already templates (R07.5.11), so callers do not change.
- **`mut` windows** (4 cases, unbuilt today) need `IndexMut` on `Slice<[D]T>` and `mut a[l..r]`
  as a place. They are out of this design's steps and stay under their debt row; A makes them
  simpler (a `mut` window is a `Slice`, one type to teach).

Cost: 7 + 4 cases and 1 port change source, each with a fix; a second table type a user may see
in hovers and errors, always printed in its key spelling (`[s.keys]Int`, `[0..=n]Int`).

### B: one type, the check stays, the spec gives in

`Array` becomes `{buf, base, lo, hi}` (fixing `rekey` and big starts); R09.3.1 becomes a range
fact like R09.3.2. Checked builds pay up to 18% on a `[D]T` parameter forever, and "the type is
the proof" is no longer true of the most common CP container. An optimizer pass could prove some
indexes whole by range facts, but a lent parameter's run is unknown inside its body, which is the
case that costs.

### Rejected

| Option | Why |
|---|---|
| Elide by ownership kind (ownership.md 3c) | parameters are lent; clones of windows are owned with `lo > 0` |
| Copy a window into a whole array where `[D]T` is wanted | renames keys and allocates (R07.4.4, `std.views-never-copy`) |
| A whole/partial flag in `Array` checked at run time | still a check; only moves it |
| Pad every run to `0..hi` (no `base`) | `[10^9..10^9+5]T` allocates 10^9 cells |

## 5. Spec changes (A)

- R09.3.1: "`a[i]` with `i: D` on `[D]T` for a finite domain `D`: always (the type is the proof)".
  A new row: "index a run `[r]T`: range facts show `i` in `r`; checked build traps R0101 with key
  and run; release unchecked".
- R04b.1.5: `[r]T` for a run `r` is a run table, indexed by `K`, valid on `r`; a declared domain's
  array covers the whole domain. R04b.1.7: `rekey` returns a run table, O(1). R04b.4.2 types
  `[s.keys]x` as `[s.keys]T`, a run table unless `s.keys` is all of a finite domain.
- R07.4.17: a lent `Slice<S>` is read as a lent `S` except where `S` is a whole `[D]T`: a function
  that reads windows takes `S: Indexed<D, T>`.
- ownership.md 3c: the representation paragraph is replaced by this design (`Array {buf}`,
  `Run {buf, base, lo, hi}`); the `own::lower` claim is deleted.

## 6. Steps, each green and measured

| Step | What | Gate |
|---|---|---|
| W0 | cases: `rekey` onto `5..8` and onto `10^9..`, `[10^9..10^9+5]Int`, a window passed to an `Indexed` param, `[s.keys]` over a slice of a declared domain, a run index trapping R0101 in the checked build; recorded as they fail | cases recorded with debt rows naming W1/W2 |
| W1 | `Run<K, T>` in std; `[r]T` for `Int` runs, `[s.keys]`, `rekey`, `z_function`/`prefix_function` build it; `domain.rs` `key_run` builds a `Run` | the 6 `rekey` wrong-traps pass; 0 worse rows; `[10^9..]` allocates `len` cells |
| W2 | windows stop reaching `[D]T`: `Coercion::View` refuses a whole `[D]T` target with the E0302 fix; `impl Window for Array` and the list-view-as-`[D]T` path deleted; std `self: [D]T` readers of windows take `S: Indexed`; the 11 cases and `cf2261d2` updated | 0 hits for each section 2 path, by the `ev!` instrumentation kept as a test; corpus ledger no worse |
| W3 | `Array {buf}`: `check_key` deleted from `get`/`swap`, `lo`/`hi` gone, `unwrap`/`clone` simplified; spec edits of section 5 | C++ census: 0 `cpl_check_key` in `Array` instances; `dp.cp` checked build within 2% of no-check; release lane rows unchanged |

## 7. Open questions

- The name `Run` (alternatives: `Keyed`, `Table`). Users mostly see the key spelling.
- Whether `Run<K, T>` with a finite `K` covering all of `K` (`[V.all]x`) should build an `Array`
  instead. Proposed: yes, when the range is syntactically `D.all` or `..`, so the common
  `[V.all] v => f(v)` keeps the proof.
