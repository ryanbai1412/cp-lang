# Compiler core: the year plan (2026-12-30)

Scope: the compiler core (syntax → items → check → lower → own → link → opt → backends, the query database, the driver). Product surface is out of scope.

Status: executing (Ryan, 2026-12-30: one session does all of it and edits this doc as needed). It orders the steps of `migration.md` and the K and I tables in `design/check.md` and `design/items.md`; those stay the place a step's gate is defined. Each fact is marked:
- **[traced]** — run on 2026-12-30.
- **[code]** — read in the code.
- **[recorded]** — it comes from the repo's own records.
- **[review]** — it comes from a review of this plan (Ryan's sessions, two passes on 2026-12-30) and has not been re-checked here.

## 1. Verdict

The design is right and stays: pure stage crates over one memoized query database, tools only through `cpl-api` (`architecture.md`, "The year architecture").

What stops it lasting a year is that three kinds of work are still done for the whole program, when the design says per item or per instance:

1. **Declarations** are one 81-field table (`Decls`), rebuilt on every edit, with std's table cloned into each program. [code]
2. **Typing answers are keyed by program and build**, so std is re-answered per program and per judge and can't be shipped prebuilt. [code]
3. **Everything from link onward is one computation.** Link, ownership check, canonical, opt, engine compile and C++ emit rerun in full on any edit. [traced]

The correctness debt has three or four causes of similar size, not one (section 3.4). What stops P3 is that an instance's name holds a whole-program fixpoint (its closure sets), so that is designed and tried before the build is split (section 4).

## 2. Three rules a test can check

- **P1. Answers below the item tree carry no absolute positions.**
  Test: inserting a blank line at the top of a file reruns 0 lowered answers, 0 lend marks, 0 instances.
- **P2. Typing answers are keyed by item, never by program or build.**
  Test: two programs, or two judge settings, share every std answer.
- **P3. No typing-layer query reads a job; program-wide work starts at `reach(job)` and is per instance after it.** The typing layer may read instances: a constant's value links and runs the slice it reaches (`consts.rs` ~545). So an instance's key holds no job: a constant's slice, a test's entry and the program share instances.
  Test: a body edit does work proportional to the instances whose input changed.

The three rules, as counters on three programs (`cco23p5`, `cco16p3`, `ccc19s4`), extend the five `incr.*` checks in `checks.toml` and are ratcheted before any workstream that moves a key.

## 2a. The end shape

Every workstream moves a query from its key today to its target key. `vis` is `items.md`'s `VisId`, the import closure an item sees (its library's, for a library item); that is what makes P2 sound. This joins `items.md` 2a and `ir.md` 2a. [review, keys today checked in `linked.rs`]

| Layer | Query | Target key | Key today | May read |
|---|---|---|---|---|
| Text | `item_tree`, `item_syntax` | file, item | same | text |
| Items | `scope`, `module_index` | module | inside `decls(root)` | names, imports |
| Items | `signature` | item | inside `decls(root)` | scope, aliases |
| Items | `members`, `impls_for`, `role` | (vis, head, name), … | inside `decls(root)` | module indexes of `vis` |
| Typing | `body`, `resolve`, `uses`, `requires` | item | (Scope, Build, tops, fn) | Items for `vis_of(item)`, `const_value` |
| Typing | `const_value` | constant site | key with build | Instance layer |
| Generic IR | `lowered` | item | (Scope, Build, …) | typed body |
| Ownership | `own_facts` (errors, lend signature, call modes) | item | `own_check(Scope, Build, tops)` | lowered, callees' lend signatures |
| Instance | `instance`, `owned`, `canonical`, `optimized` | instance key, no job | inside `program(BuildKey)` | lowered, `own_facts`, other instances by key |
| Job | `reach(job)`: reachable keys, closure-set contents, global slots, numbering | job | inside `program` | Instance layer |
| Job | `engine_code(job)`, `cpp(job)` | job | inside `program` | per-instance code, `reach` |

Where each build input belongs:

| Input | Belongs in | Why |
|---|---|---|
| Root file | `vis` of program items; job | a library item never sees it |
| Judge | one query for the memory rule; job | read once in check (`stmt.rs:1542`) |
| Kept checks | instance key, absolute; a body records each call's ask relative to its caller | `with checks(..)` makes distinct callee instances (`instances.rs:160–239`) |
| Entry (program or a test) | job | changes roots, not instances |
| Events (trace) | instance key, or a pass over instances | `add_events` rewrites instance bodies |
| `@fast` bodies | instance key | chooses an instance's body |
| `opt_limit` | job, debugging only | |
| Library and compiler build identity | artifact header | W4 |

Rules the shape fixes:
- **Kept checks.** Lowered generic IR keeps every check, tagged with its name; the first instance pass drops what the key does not keep. A checked and a release build share typing and lowering, no instances.
- **Closure sets in instance keys** hold the set's contents: its closure keys, sorted. Contents come from the key with no job: a call's added set is `grown(callee key)`, a per-key least fixpoint, and a global's is `grown` of what the program puts there. Names (the call site, global or fn that owns the set) were tried first and failed: keys nested down the call chain and an inserted call renamed every key below it (`ir.md` 2b). A fn value's layout is the union of its members' captures, so no boxing. [code: `InstKey { func, targs, sets }`]
- **Positions.** IR holds site ids relative to an item; only the driver turns a site into a line. C++ source maps and stack traces read the same table (`prog.origins`).
- **Ids** are a function of (library, module path, item), not interning order (`Keyed::counted(salt)`, `collect.rs:225`, today), so an artifact loads without renumbering. Fixed in W2, the last cheap moment.
- **Std artifact** is memo persistence: every query whose key is under one `vis`, with build id and library hash in the header. User libraries get the same path. Contents: item trees, items answers, typed bodies, lowered IR, `own_facts`, constant values.
- **Queries** are defined in stage crates against a `Cx` trait (`items.md` 2b); the driver registers them. Test: no driver `compute` matches on a `Ty`, an IR node or syntax.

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
- **After M and W1** (12-30, release, a blank line at the top): no body, lowered or lend reruns, but `decls` still changes (its spans move), so every later stage reruns. Self ms: link 40.8, own_lower 15.6, opt (`program`) 17.8, decls 14.2, canonical 9.2, C++ emit 2.9; 105 ms wall. W2 removes the `decls` rerun; W7 the rest. [12-30, after W2's first two steps (debug): `decls` is not made again (it records `decl_inputs`), and link, own_lower and canonical do not rerun: link reads `found`, every message where it was said, and only a failed build reads the load to place them. `optimized(BuildKey)` is its own query and reruns nothing on that edit; `program` only places the origins' lines from the load (15 → 7–10 ms debug, most of it revalidating `optimized`'s reads), and C++ emit reruns because it prints lines; relative lines there are W7's.]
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

**`Counter<K, 0..=10>`** [review, traced with `--log impls=trace@*Add`]: lookup finds `impl Add for Int` and chooses it; the bound then fails with `args=0..=10 got=unmet` (`oblige.rs:427`). `Add`'s right-hand type defaults to `Self` (`0..=10`) and is compared with the impl's `Int` without widening. So it is ranges as trait arguments in impl matching: solver work (W5), not lookup.

**The 207 wrong rejects by cause** [review, from messages, not traced row by row]: views lacking what they view ~24; impl search on built-in shapes (ranges, fn values, `List`, `Set`, optionals) ~25; member lookup ~25–35; unbuilt features reported as wrong rejects ≥18; range widening inside a generic ~3 of the 40 E0302.

**Unification** [code]: `unify_now` is structural with no subtyping, so `List<0..=49>` does not fit `List<0..=99>`. Ranges widen only on the outermost type, through an ordered 8-row coercion cascade.

### 3.5 Structure [recorded, `arch-allow.toml`]

- 716 catch-all match arms: check 227, items 137, syntax 96, engine 50.
- 228 hash-order spots, mostly in items' `decls` and `collect`.
- 78 fns over 80 lines. The top four are all in items: `layer` 870, `add_fn` 470, `trait_impl` 390, `merged` 250.
- Items' share goes away with `Decls`. The checker's goes with one lookup and K9.

### 3.6 Stage order

The design doc (`ir.md`) says canonical → own::lower → opt. The code does link → own::lower → canonical → opt. `cpl-opt`'s header says the interpreter runs canonical IR, and the tests run it on raw IR. [code] Keeping the code's order means [review]:
- the reference interpreter implements every form canonical removes (views, iteration, generators): its keyed-slice and `rekey` failures are that surface;
- canonical runs on owned IR and must keep "moved or dropped exactly once" (it takes `cpl_own::expand_calls` for this);
- `canonicalize` lives in `cpl-link/src/canon.rs`; once instances are queries it is a per-instance pass and moves to the passes;
- `ir.md` 2a's stage table is rewritten, not annotated.

The IR verifier already runs after link, own::lower, canonical and opt in every compile; it is missing only after each optimizer pass. [review]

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
| G | **Gates.** P1–P3 as counters on `cco23p5`, `cco16p3`, `ccc19s4`, extending the `incr.*` checks; the blank-line counter also counts `own_check`, `decls` and `program`. | S | ratcheted in `checks.toml`  **Done 12-30:** `incr.core-plan-gates`. After W1 a blank line at the top reruns only `decls` (1); a body edit reruns body ≤2, lowered 1, lends ≤2, own_check 1, decls 1, growing 1. |
| W0 | **Nightly green.** Fix each cause that still fails. One architecture doc: the end shape above and `ir.md` 2a's stage table rewritten. Does not gate W1. Left after the 12-30 runs: `parallel_agree`, once sharded, fails for real [traced 12-30: on N threads a warm database asks 1-5 `decl_read` `ItemsF` keys of `std.domains.Domain`'s fns (`ord`, `range`, `counted`, `all`, `mask`) more or fewer than on one, verdicts equal; which query asks them is still open]; `corpus-front.p95` 103 ms against 100 on one run, 89 ms on the scheduled run after it (noise; watch it); coverage lacked `cargo-llvm-cov` (fixed). | S–M | 3 green nightlies in a row |
| M | **Measure `program`.** Split it into four whole-program queries: link, own::lower, canonical, opt. | S | `perf --by query` shows each  **Done 12-30:** `link`, `own_lower`, `canonical`, `program` (opt + verify) in `cpl-driver/src/linked/staged.rs`; an opt limit or `@fast` setting reuses link and canonical. |
| W1 | **P1.** `Func.line` becomes `written` (order is already `FuncKey`'s `cmp_in`); its 3 readers fixed. | S | blank line at top: 0 lowered, 0 lends rerun  **Done 12-30.** A blank line between two items rechecks no body either: a block's `Dedent` now sits before the blank and comment lines after it, so they are in neither item's text. |
| W2 | **Items I5 (role conflicts) → I6 → I7,** [12-30, role conflicts: builds make std in one pass (`std_decls`), where a second claim is E0202 (`again`); only the test-only by-groups path merges by first claim, and its test (`std_groups`) fails on any error, so a conflict cannot ship. That path goes with `StdGroupDecls` at I7.] with path-based ids. Per-module and per-item declaration queries, no std clone. Editor half of P3: `front()` stops at items. Known gaps: a fn returning a fresh domain re-checked 33 bodies, now 13 [12-30: a fresh domain's end slots are keyed by `DomId` (`fresh_key`), a body that reads by key declares one only as it reads it (`load_fresh`), and the domain lists moved out of `decl_basics` into `decl_doms`, which only the top level and std read; the 13 left are std bodies in the program's scope and the new fn's, from per-item reads the new domain's rows change; still open]. Role conflicts [checked 12-30]: a program or library's second filler is E0202 (`once`), as R11.6.1 says, but the message names one filler, not both; only std groups merge first-claim (`merged_roles`), and `std_groups`' whole-versus-made test fails on a second claim, so it cannot ship. A body edit makes no `decls` [12-30: `decls(root)` records `decl_inputs(root)`, what `collect` reads of the program's modules (forms, record shapes, literal unions, generic items whole), and reads the load covered; the body edit test makes it once]. | L | `Decls`, `collect`, the view traits deleted; body edit reruns no `decls`; read re-validations per edit < 100 on `cco23p5` |
| W2e | **Editor index per item.** `index.rs`, `docs.rs`, `check_only.rs`, `host.rs` (~2k lines) rebuild from every body per edit, 39–48 ms at 5k lines. [review] | M | index work proportional to items edited |
| W2′ | **Order change (12-30), reverted the same day.** W2's rest (I6, I7) was moved after W4 on the claim that W4 needs no `Decls` gone. That was wrong: the std artifact persists per-module item answers (std-artifact.md decision 1, A3 needs I6), not `Decls`, whose syntax trees and ~45 maps would need an encoder only to be deleted, and std would still parse. Cold `print(1)` (12-30, release, `xtask perf`): 0.81 s, of which `std_decls` 516 ms self, std `parse` 208, `std_read` 120, `std_parsed` 85, `std_records` 65; the program ~25 ms. So I6 → I7 → W4. | — | — |
| W6 | **P3, ownership.** `own_facts(item)`. One query owns "which fn values reach a global's set", read by ownership and by `reach` (today `growing(scope)`, `fed` and `Grown::Global` look like that one fact [review, not checked]). Lend marks move into `cpl-own`. Settle the 4 open decisions in `ownership.md`. Uncalled closed fns stop being linked. [12-30, first step: a program's `own_check` is per group: `own_group(g)` checks fn `g`'s bodies with every group they reach (calls, fns held as values, the top level's when a body names a global) and reports only its own (`cpl_own::check_of`); `own_check` puts them in one check's order (`in_order`) by `group_keys`. A body edit in `cco23p5` checks 3 groups of 13: ownership 22 → 6 ms (debug), and `own_check` is cut off when their errors are equal. Cold it costs 30 ms against 14, since a group checks with the bodies it reaches (`group_funcs`, shared); `own_facts` summaries replace that walk next.] [12-31, second step: `own_group(g)` checks only item `g`'s bodies and reads every other body through `own_facts(item)` (`BodyFacts`, from the item's bodies alone), `lent_result(lambda)` (least fixpoint, replaces `NEST`) and `fed(scope)`; `group_funcs` no longer walks reached groups, and std goes through the same items. A body edit in `cco23p5`: 1 `own_facts`, 1 `own_group` (was 2); ownership 4.7 → 0.5 ms (debug). Cold: `own_group` 33–48 → 5 ms. Decision 808.] [12-31, third step: `fed` and `Grown::Global` are one input, not one answer (ownership.md §2): ownership reads the checker's `SetAdds.globals` through `global_sets(scope)`; link keeps its reach-dependent, instantiated sets. Decision 809.] [12-31, fourth step: lend marking is `cpl-own`'s (`mark_group`, `mark_top`, `names_a_global`, `lent_copy` in `lend/group.rs`); the driver's `marks.rs` is gone and the driver only asks for the answers. No query or answer changes.] [12-31, fifth step: a build's key carries its `RootSet`: a run, the judge's and C++'s link only what main reaches; a session's (`RootSet::Callable`) also every closed fn, for `Session::call`. Checking and typing keys drop it, so both share every answer before link. 120 conformance cases link 257 fewer instances (most: `std-models/augbag` 309 → 285), none more. Decision 810.] | M–L | body edit: 1 `own_facts` rerun |
| W3 | **P2.** Std answered under its own `vis`. Kept checks relative in bodies, absolute in instance keys; generic IR keeps them tagged. Judge memory rule its own query. | M–L | two programs and two judges share every std answer |
| W3a | **Judge out of checking (12-30, done).** A body's answer records each array's peak at the input bounds; E0904 is said by comparing peaks with the judge (`BodyAnswer::said`). Check-layer keys use `Build::checking()` (no judge); `Body`/`Top` assert it. Test: a build for another judge reruns no `top`, `body` or `lowered`. Left for W3: std under `Scope::Std` in program builds, kept checks relative, `entry` out of fn-body keys. | S | done |
| W3b | **Std answered as std in program builds (12-30, done).** `fn_key` routes a std fn to `(Scope::Std, checks, entry Program, tops false)` for `body`, `lowered`, `uses`, `requires` and `ret_cycle`, so a second program, or a test build of one, checks only its own bodies (test `a_second_program_checks_no_std_body_again`). Std bodies read fresh domains by key, as a program's do; a std body asking its own `needs_array` no longer cycles. Per scope still: `expansive` (`growing(std)` checks all of std: cold check 0.9 s → 7 s), `check_reach`'s key (a std trait fn runs program impls), and ownership's groups (W6). Left: kept checks relative, so `checks` leaves std keys. | S | done |
| W3c | **Checks relative in bodies (12-30).** A body keeps `Keeps`, the checks its `with checks(..)`/`unchecked:` turn on or off over the build's; lowering resolves them over the build, and a copy's key keeps only what differs from the build (`Keeps::against`). `body`, `copy`, `top`, `const_value` and what they read key by `Build::typing()` (no judge, every check), so a release build re-checks no body (test `a_release_build_checks_no_body_again`). Consequence: constants are always run checked, in release too: an overflow in a constant is an error in every build. Lowering and ownership keep the build's checks until W7 makes generic IR keep checks tagged. | M | in review |
| W4 | **Std artifact** as memo persistence under one `vis`. | L | cold check of `print(1)` ≤ 150 ms; 0 std queries computed on load |
| D1 | **Decision 1, then W5: checker K5, K8, K9.** Solver owns unification (incl. ranges as trait arguments, `Counter<K, 0..=10>`), types interned, no `Decls` reads, layers and caps. | L | cpl-check rows in `arch-allow.toml` = 0 |
| W11 | **Member lookup.** (a) one resolve step for what the base denotes, returning one enum; (b) the cascades replaced by `members(vis, head, name)` and `impls_for`, built-in types through `Head::Core` and ordinary std impls. Nothing else. | L | lookup's wrong rejects at 0; no std names in the compiler |
| W11a–d | **Four separate designs:** views keep keys and have what they view; `Domain` as a trait; range facts in IR types; `filter`/`map` as std code. | L each | their wrong rejects at 0 |
| W7 | **P3, build. Last.** After the closure-set design and its trial: instances keyed without job, calls by key, numbering in `reach(job)`; owned, canonical, optimized, engine code per instance. Closes p1.9 (parallel front end). Argued from constants (each constant slice relinks and recompiles today) and the 27x engine gap, not edit time: `program` is 10–50 ms, inside every stated budget. | L | body edit on `cco23p5`: re-emit only changed instances; constant slices share instances |
| W8 | **C++ size,** after W7 decides what `cpp(job)` is. Runtime prelude size can start any time. | M–L | `cco23p5` ≤ 32 KB; `print(1)` within its budget |
| W9 | **Driver is query wiring only,** tested as above. One diagnostics vocabulary for CLI, editor and API. | M | no driver `compute` matches on `Ty`, IR or syntax |
| W10 | **Interpreter fixed as the reference.** Verifier after each optimizer pass. Differential fuzzing across the three backends. | M | interp 0 wrong |
| W12 | **Remaining language forms.** ~70 core `Unbuilt` forms; the rest of the wrong rejects, 77 wrong errors, 5 wrong accepts. | L | those counts at 0 |
| W13 | **Dev loop,** early: `land`'s cases suite took 11 minutes [review]. | M | `land` < 3 minutes for a one-crate change |
| W14 | **Allowance burn-down,** continuous. | ongoing | `arch-allow.toml` empty |
| W15 | **Engine speed.** 27x C++ on one program against a 5x requirement; profile first. | M | within the requirement on the bench set |

**Order** (review 2, 2026-12-30): G → M → W1 → W2 (+W2e, I6 after W6/W3) → W6 → W3 → W2 I6/I7 → W4 → D1/W5 → W11 → W7 → W8. W0 and W13 go early and gate nothing. D1, W5 and W11 are all in `cpl-check`, so they run one after another. Beside the main line: the wrong-reject triage as a committed table, W11a's std and spec half, W8's prelude, W10, W15. W14 runs throughout.

## 5. Calls made (Ryan may overrule any)

- **Stage order:** the code's order wins and the docs get fixed. The interpreter keeps running IR from before canonical and opt, so it checks both.
- **Reference interpreter:** fix it, don't delete it.
- **Kept checks:** relative in a body's answer, absolute in the instance key (section 2a). This is the route to P2.
- **Closure sets:** instance keys name sets, they don't hold their contents; tried before W7.
- **Ids:** path-based, fixed in W2.
- **Queries:** defined in stage crates behind `Cx`; the driver registers them.
- **Timings:** release only, each tied to a named program.

## 6. Decisions for Ryan

1. **Ranges inside generic arguments** (and as trait arguments, which `Counter<K, 0..=10>` needs). Few rows depend on it directly (~3 E0302 plus range `Add` ~5), but the solver (W5) is built on the answer.
   - **Widen:** `List<0..=49>` fits `List<0..=99>` in read-only positions. Keeps the proofs. Ranges choose storage width (8–64 bits), so widening across widths is an O(n) copy or a narrow-reading view; a hidden O(n) breaks "costs are visible".
   - **Erase:** ranges become `Int` inside generics. Simpler; loses the proofs.

   Decided (12-30, Ryan approved): a range argument widens only where it is free and nothing writes through the narrower type. Moved or read-lent at the same storage width: widens (R04.4.24 already says `List<0..50>` moves free). Other width: E0302 naming both widths and the fix (decision 246's reason). `mut` lend: exact. Fn value params and returns: widen always (registers are 64-bit), which settles QUESTIONS' fn-value item as (a). User struct `T`: variance from its fields. Trait arguments: exact. Unify stays equality; widening only at coercion sites; two args binding one `T` take the smallest same-width covering range, else ask for `f<..>`. Erasure rejected: width through generics is R03.1.7. The range `Add` rows (~5) are a checker bug against R03.1.4, not this decision.
2. **`Domain` as a trait users can implement, and variadic generics** (W11). Default: spec them, mark `Ryan to review`, keep building.

## 7. What this plan still rests on

- **One program for timings.** Every release number is from `cco23p5`, plus the bench record.
- **Checker read in part.** Read in full: member lookup, `unify_now`, `coerce`, the impl search entry points. The other ~28k lines are sampled.
- **Ownership, link, engine:** the driver loops and state were read, not every rule.
- **Items marked [review]** are not re-checked: the one-fact claim for `growing`/`fed`/`Grown::Global`, the wrong-reject triage, the split of `program`'s time.
- **Closure-set layout:** settled by the W7 trial (`ir.md` 2b): sets by contents, layout the union of members' captures.
