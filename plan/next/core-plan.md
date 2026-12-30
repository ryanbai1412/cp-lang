# Compiler core: the year plan (2026-12-30)

Scope: the compiler core (syntax → items → check → lower → own → link → opt → backends, the query database, the driver). Product surface is out of scope.

Status: executing (Ryan, 2026-12-30: one session does all of it and edits this doc as needed). It orders the steps of `migration.md` and the K and I tables in `design/check.md` and `design/items.md`; those stay the place a step's gate is defined. Each fact is marked:
- **[traced]** — run on 2026-12-30.
- **[code]** — read in the code.
- **[recorded]** — it comes from the repo's own records.
- **[review]** — it comes from a second reading of the plan and has not been re-checked here.

## 1. Verdict

The design is right and stays: pure stage crates over one memoized query database, tools only through `cpl-api` (`architecture.md`, "The year architecture").

What stops it lasting a year is that three kinds of work are still done for the whole program, when the design says per item or per instance:

1. **Declarations** are one 81-field table (`Decls`), rebuilt on every edit, with std's table cloned into each program. [code]
2. **Typing answers are keyed by program and build**, so std is re-answered per program and per judge and can't be shipped prebuilt. [code]
3. **Everything from link onward is one computation.** Link, ownership check, canonical, opt, engine compile and C++ emit rerun in full on any edit. [traced]

Most of the correctness debt has one cause: member lookup is a stack of special cases, not one mechanism (section 3.4).

## 2. Three rules a test can check

- **P1. Answers below the item tree carry no absolute positions.**
  Test: inserting a blank line at the top of a file reruns 0 lowered answers, 0 lend marks, 0 instances.
- **P2. Typing answers are keyed by item, never by program or build.**
  Test: two programs, or two judge settings, share every std answer.
- **P3. Program-wide work starts at `link(job)` and is per instance after it.** The editor path never links.
  Test: a body edit does work proportional to the instances whose input changed.

## 3. Evidence

### 3.1 What an edit costs today [traced, release build, `tests/v02-snapshot/cco23p5/port.cp`, 268 lines, 127 instances]

Self time per query, ms:

| Edit | Bodies re-checked | link | decls | own_check | lends | C++ emit |
|---|---|---|---|---|---|---|
| signature + its caller | 2 (2.2 ms) | 37.7 | 10.0 | 8.9 | 5.4 (10 reruns) | 2.3 |
| add a fn | 1 | 39.4 | 10.7 | 8.9 | 7.6 (15) | 2.4 |
| add a struct | 0 | 41.3 | 11.9 | 8.8 | 7.5 (15) | 2.4 |
| global initializer | 0 | 34.5 | 10.0 | 9.0 | 0 | 2.4 |

- **Works:** body checks are per item, and a signature edit re-checks only the fn and its caller.
- **Doesn't:** 60–85 ms of whole-program work per edit, against about 2 ms that is needed.
- **Line shifts:** adding an item re-lowers 9–10 fns below it and reruns 15 lend marks (P1).
- **Read re-validation:** about 3,190 recorded declaration reads are re-validated on any edit that changes the table.
- **Already improved:** commit `4bb76aa4ee` makes the top level read items one at a time. The traces above predate it. [review]

### 3.2 Cold start and run [traced, release, same program]

- **Cold check:** 0.70 s. The repo's bench record says 605–796 ms on two other programs, against a 150 ms budget. [recorded]
- **Where it goes** (debug, 10-line program): std's declaration table is 554 of 859 ms; checking bodies is 33 ms.
- **Run:** the engine takes about 1.7 s on a 20,000-node tree; the emitted C++ at `-O2` takes 0.064 s. That is about 27x, on one recursive program.
- **C++ size:** 166,748 bytes for this program. The requirement is at most 32 KB (`requirements.md:36`), so it is 5x over.
- **Tooling gap:** `perf --run` shows per-call rows only, so the run path can't be profiled per query.

### 3.3 Why each whole-program step is whole-program [code]

- **Declarations.** `Declared(root)` calls `collect`, which clones std's table (`collect.rs:222`) and layers the program on it. `collect::layer` is 870 lines. Lower, own and link read declarations only through narrow traits, so deleting `Decls` does not touch them.
- **Body keys.** `Body`, `Lowered`, `Uses` and `Lends` are keyed `(Scope, Build, …)`. `Build` is judge + kept checks + entry.
  - The judge is read once (`stmt.rs:1542`, array memory over the judge's limit).
  - Kept checks are read in about 8 places **and are written into the instance keys a body's answer holds** (`instances.rs:160–239`). This is the hard part.
- **Ownership check.** `OwnCheck` is keyed `(Scope, Build, bool)` and loops over every fn. Inside, `cpl_own::check` already works body by body. One fact is truly cross-body: `fed(global, set)`, the fn values any body stores in a global's closure set.
- **Link.** `make_one` already builds one instance from one key. What ties it to the program:
  - calls name instances by index in creation order;
  - shape tables and global slots are filled as side effects;
  - closure sets grow to a fixpoint across instances (`sets.rs`).
- **Engine.** `Engine::new` compiles the whole program on every run. It lays out every fn's frame first, then compiles blocks.
- **C++.** One `emit(program) -> String`.
- **`Func.line`** has three readers:
  - ownership's sort key (`own/lib.rs:41`);
  - link's `line != 0`, meaning "user-written" (`linker.rs:67`);
  - call-stack traces, which skip frames with `line == 0` (`cpl-ir/src/run.rs:623`).

  Link copies it twice. Diagnostics and the C++ `cpl_at` already go through a site → line table.

### 3.4 Correctness [recorded, `tests/status.tsv`]

- **Checker:** 251 unbuilt, 207 wrong rejects, 77 wrong errors, 5 wrong accepts, 12 timeouts.
- **Wrong rejects by code:** E0606 "does not implement" 49, E0203 "no member" 46, E0302 mismatch 40. That is 135 of 207.
- **Of the 251 unbuilt, about 70 are core language.** The rest are lints and CLI commands, which are out of scope here.
- **Interpreter:** 22 wrong outputs, 19 wrong traps, 6 unbuilt. They group into:
  - keyed slices and `rekey` (~12)
  - which trap is named (~10)
  - print formatting (~6)
  - read traps (~4)

  It is written from the spec, not from the engine's ops, so it is a real second opinion. [code]

**Member lookup** [code]:
- `member()` (`member.rs:873`) is a 12-step first-match cascade on the *syntax* of the base, before the receiver is typed.
- `member_on()` (`member.rs:1140`) is an 11-step cascade on the typed receiver.
- `extension()` (`lookup.rs:66`) is a 4-step fallback whose comments name the std cases its order was tuned for.
- About 20 entry points in total. Precedence lives in code order. A type gets members only if some branch knows its shape.

**Not yet known:** why `Counter<K, 0..=10>` reports "`0..=10` does not implement `Add`". `head_fits` is not the cause: it gives an int range `Int`'s impls. The failing path is a bound on a type argument. It must be traced before the lookup design is written.

**Unification** [code]: `unify_now` is structural with no subtyping, so `List<0..=49>` does not fit `List<0..=99>`. Ranges widen only on the outermost type, through an ordered 8-row coercion cascade.

### 3.5 Structure [recorded, `arch-allow.toml`]

- 716 catch-all match arms: check 227, items 137, syntax 96, engine 50.
- 228 hash-order spots, mostly in items' `decls` and `collect`.
- 78 fns over 80 lines. The top four are all in items: `layer` 870, `add_fn` 470, `trait_impl` 390, `merged` 250.
- Items' share goes away with `Decls`. The checker's goes with one lookup and K9.

### 3.6 Stage order

The design doc (`ir.md`) says canonical → own::lower → opt. The code does link → own::lower → canonical → opt. `cpl-opt`'s header says the interpreter runs canonical IR, and the tests run it on raw IR. [code]

### 3.7 Nightly [traced]

It has failed every night since at least 12-12. Five separate causes [review] over that period:
- the scripts' unit tests;
- an editor-recovery E9999 in shard 5, now fixed;
- `xtask front` over its time budget;
- prelude-signatures;
- `skill-prose.py` looking for a release binary the job doesn't build — the only failure in the latest run.

## 4. Workstreams

Sizes are agent time: S under 2 h, M about half a day, L a day or more. **Every "done when" timing means a release build, on the named program.**

| # | Work | Size | Done when |
|---|---|---|---|
| W0 | **Nightly green.** Fix each of the five causes that still fails. One architecture doc with the stage order written once. | S–M | 3 green nightlies in a row |
| W1 | **P1.** Replace `Func.line` with an item-order key and a `written` flag; fix its 3 readers. Add the line-insertion test. | S | blank line at top: 0 lowered, 0 lends, 0 instances rerun |
| W2 | **Items I5 (role conflicts) → I6 → I7.** Per-module and per-item declaration queries, no std clone. Includes the editor half of P3 while in that code: `front()` stops at items. | L | `Decls`, `collect`, the view traits deleted; body edit reruns no `decls`; read re-validations per edit under 100 on `cco23p5` |
| W3 | **P2.** Std answered under its own scope. Kept checks become a link-time input, so they leave body keys, instance keys and `own_check`'s key. The judge memory rule becomes its own query. | M–L | two programs and two judges share every std answer |
| W4 | **Std artifact,** after W2's I6 and W3. | L | cold check of `print(1)` ≤ 150 ms; 0 std queries computed on load |
| W5 | **Checker K5, K8, K9.** Solver owns unification and types are interned; no `Decls` reads; layers and caps. | L | cpl-check rows in `arch-allow.toml` = 0 |
| W6 | **P3, ownership.** `own_check` per item, plus a keyed query for `fed(global, set)`. Lend marks move from the driver into `cpl-own`. Settle the 4 open decisions in `ownership.md` first. [review] | M–L | body edit: 1 `own_check` rerun |
| W7 | **P3, build.** `instance(job, key)` with calls by key and numbering as a last step; closure sets as a fixpoint query; owned, canonical, optimized and engine code per instance; `perf --run` shows build queries. | L | body edit on `cco23p5`: relink and re-emit only changed instances; whole-program work ≤ 10 ms |
| W8 | **C++ size.** Emit only what a program reaches; shrink the runtime prelude. | M–L | `cco23p5` ≤ 32 KB; `print(1)` within its budget |
| W9 | **Driver is query wiring only.** One diagnostics vocabulary shared by CLI, editor and API. [review] | M | about 4k lines; nothing but queries exported |
| W10 | **Interpreter fixed as the reference.** IR verifier after every pass. Differential fuzzing across the three backends. Stage order made true in code and doc. | M | interp 0 wrong; verifier on in every test run |
| W11 | **One member lookup.** First trace the `Counter<K, 0..=10>` rejection. Then one ordered candidate table with precedence in the spec; ranges, optionals, slices, cuts and cells as ordinary std impls. Then the other general mechanisms: `Domain` as a trait, views keep keys, range facts in IR types, `filter`/`map` as std code. | L | the 135 E0606/E0203/E0302 wrong rejects at 0; no std names in the compiler |
| W12 | **Remaining language forms.** The ~70 core `Unbuilt` forms; the remaining wrong rejects, 77 wrong errors, 5 wrong accepts. | L | those counts at 0 |
| W13 | **Dev loop.** `land`'s cases suite takes 11 minutes [review]; bring it under the repo's 3-minute rule. | M | `land` under 3 minutes for a one-crate change |
| W14 | **Allowance burn-down,** continuous, with a final sweep. | ongoing | `arch-allow.toml` empty |

**Order:** W0 → W1 → W2 (through I6) → W3 → W4 → rest of W2 → W5 → W6 → W7 → W8 → W9. W10–W12 can start any time after W2, because they touch different crates. W13 goes early if it is slowing every landing. W14 runs throughout.

**Two known gaps to close inside W2** [review]:
- a fn returning a fresh domain still re-checks 33 bodies;
- when two std groups claim one role, the first claim wins silently.

## 5. Calls made (Ryan may overrule any)

- **Stage order:** the code's order wins and the docs get fixed. The interpreter keeps running IR from before canonical and opt, so it checks both.
- **Reference interpreter:** fix it, don't delete it.
- **Kept checks:** a link-time input, not part of a body's answer. This is the route to P2.
- **Timings:** release only, each tied to a named program.

## 6. Decisions for Ryan

1. **Ranges inside generic arguments.** About 40 wrong rejects depend on it.
   - **Widen:** `List<0..=49>` fits `List<0..=99>` in read-only positions. This keeps the proofs in the types, and needs variance rules.
   - **Erase:** ranges become `Int` inside generics. It is simpler, and loses the proofs.

   The lean is towards widening.
2. **`Domain` as a trait users can implement, and variadic generics** (W11). Default: spec them, mark `Ryan to review`, keep building.

## 7. What this plan still rests on

- **One program for timings.** Every release number is from `cco23p5`, plus the bench record.
- **Checker read in part.** Read in full: member lookup, `unify_now`, `coerce`, the impl search entry points. The other ~28k lines are sampled.
- **Ownership, link, engine:** the driver loops and state were read, not every rule.
- **Items marked [review]** are not re-checked.
