# Design: the link crate's shape (cpl-link)

Status: revision 2.1, 2026-12-04 (rev 2 plus a second correctness review: consts, growth, sides). Owner: the lead session. Implementers build exactly this; a change
to it is an edit to this doc first, reviewed like the original.

## 0. Changes from revision 1 (09253c486)

Four independent reviews (durability, correctness against the code, simplicity, requirements
and proof) approved the Linker/instance cut with changes. What changed, and why:

- **The instance compute returns a value (`Made`) instead of writing the `Linker`.** Rev 1's
  `Maker` held `&mut Linker` and interned numbers straight into the IR, so p1.9 would have had to
  redo it. Now a `Maker` reads the `Linker`, writes only the caches that become p1.9 queries,
  and returns `Made`; `Linker::merge` numbers. (5.3, 5.4)
- **A `Typer` is split from the `Maker`.** Work outside any instance (globals' types, closed
  fns' sets, trace instances, `grown`) used a fake "instance 0" whose calls counted as main's.
  It now runs on a `Typer` with no instance frame. (5.3)
- **The second loop is deleted, not merged.** Rev 1 misread it: it runs only after the worklist
  broke on an error, re-reports `unlowered`, and after a domain-type-arg refusal makes every
  later key with no `LIMIT`. (1, 5.2)
- **`same-ir` compares link's real output.** `--stage raw` is lowering's output, sorted, with
  events off. It now compares `Program::emitted()` with events off and on, link's `Vec<Reach>`
  and the diagnostics, runs the head twice, and covers driver programs and the corpus. (7.1)
- **`held_itself` is fixpoint state, not session state** (it is a sticky latch). (3, 5.2)
- **The 2b.2 gate is mechanical** (a grep that must be empty), and C5 lands before it. (4, 6)
- **p1.9's remaining steps are commits C7–C9 of this doc**, since `Db::each` and bottom
  fixpoints now exist. (6)
- Smaller: `Reaches` renamed `Taken`; `Consts` becomes `Globals`; `table.rs` holds data only;
  wrong-side functions moved; `captures_busy` and `named_busy` deleted; counts corrected;
  requirement rows for wasm, compile speed and broken code given real proofs; `arch.no-cell`
  gets a check row.

## 1. What this is and why now

`cpl-link` is contract 5 (`plan/next/architecture.md`): generic IR -> one `Program` of
instances, function-value sets closed, the representation of each slot chosen. Its algorithm is
right and its outputs pass every backend comparison. Its shape is not year-grade:

- `src/lib.rs` is 1948 lines (allowance 1950). `link()` is 230 lines, `thread_values` 180,
  `ty` 140, `expr` 110, `uses` 90 (`arch-allow.toml` fn-lines).
- One `Link<'a>` struct of 42 fields, built in one literal, holds unrelated kinds of state
  (section 3). Every method sees all of it.
- Five `RefCell`s and one `Rc` exist only because `body(&self)` mutates the reached-bodies cache
  from `&self` methods; the post-link `Rw` has a `Cell<bool>` (`no_source`).
- A second per-instance loop (`lib.rs` ~463-489) runs only after the worklist stopped on an
  error. It pushes `unlowered` a second time, and after a domain-type-arg refusal it makes the
  refused instance and every later one with no `LIMIT` (dispatch growth can then loop).

This doc is **not** a file split. `plan/next/design/db.md` 5c fixes where link is going (p1.9):
each instance its own query listing its calls by key, the program-level linker numbering waves,
`grown` sets as fixpoint queries, no `Rc`/`RefCell` in layer crates. Any split that does not cut
along the instance / program line is redone in p1.9. So C0–C6 do db.md 5c step (3) in the shape
p1.9 needs, and C7–C9 do steps (4)–(5).

## 2. Requirements it serves

| Requirement | Mechanism here | Proof |
|---|---|---|
| Programs run the same on interp, engine and C++ (backends.md 4a) | behavior-preserving except the stated changes (5.2, 5.3) | `refactor.same-ir` (7.1) on every commit; CI `cases.conformance --cxx` per tip (I2) |
| Link errors are the closed list of ir.md 5a, with the user's call chain | `Copies` keeps the asker chain; `grows` returns the `Growth` and `merge` records it | `core-08/{polymorphic-recursion-is-an-error, fields-of-a-type-parameter-that-grows-is-e0319, growth-through-a-trait-fn-is-an-error}`, `crates/cpl-driver/tests/programs/n_growing_type_through_two_fns.cp`, and new `core-08/walk-of-a-field-that-grows-is-e0319.cp` (C0) pinning the `a` -> `b` chain |
| Known drift from ir.md 5a, stated not hidden | `Growth::Dispatch` (per-decl `LIMIT` = 400) carries no chain; `Unbuilt::DomainTypeArg`; the `ConstArg::At` internal error; ir.md 5a's depth > 64 and layout > 2^31 are not built | recorded in `plan/next/gap.md` by C0; not claimed here |
| Deterministic output (arch.purity) | no new hash-ordered iteration; moved code keeps its order | `same-ir` runs the head twice (7.1); nightly `case.determinism`; `hash-order` count may only fall |
| Parallel front end, verdicts equal at 1 and N threads (p1.9) | no cells in `cpl-link`; `Program` and `Taken` are `Send + Sync`; one instance's work is a value (`Made`) | `arch.no-cell` (C2); a static assertion (C2); `case.parallel-agree` at C9 |
| Run/build latency after an edit (db.md 190) | C9 makes each instance a query with early cutoff | not proven by C0–C6: field privacy (I5) keeps the read/write set honest; proven at C9 by `case.parallel-agree` and at p2.1 by `counter.edit-work` |
| Compile speed (ir.md 5: link + opt < 100 ms for 500 lines; `editor.run-build` 300 ms) | no new `Func` clone per `body()` (`Body` holds an `Arc`); merging is linear in calls | `counter.instances` (`cargo xtask work`) in 7.2; `same-ir` sums link stage time (`cpl-dev perf --by stage`) for base and head and prints the ratio as a report, never a gate (parallel runs make it noisy); the lead reads it before landing; the gate is IR equality |
| Runs in the browser with the same answers (`site.wasm-pure`) | link stays pure; `Arc` builds on wasm32 | `cpl-wasm.smoke` in CI on C2, C4 and C9 |
| Broken and incomplete code | out of scope by contract: the driver links only a program that checked clean (`cpl-driver/src/lib.rs` ~878) | C0 adds the driver test `link_never_runs_on_a_program_with_errors`: build a broken file with `--log link=debug` and assert the trace has no `link`-topic event (`log_instance` emits one per instance), that the build is not built, and that `db.computed()` has no `instance` entry, the query only link's adapter asks (`cpl-driver/src/lib.rs` `instance`); the clean file computes `instance` (`linked` names no query: link runs inside `program`, which runs for broken files too, and `per_instance` is the checker's) |

## 3. Current state, by evidence

`Link<'a>` (`src/lib.rs`), grouped by the state each field belongs to:

| Group | Fields | Used by |
|---|---|---|
| Inputs | `d`, `trace`, `structs_in`, `generic`, `bodies`, `top` | everywhere |
| Bodies taken (all `RefCell`) | `domains`, `made` (`Rc<Func<Ty>>`), `asked_bodies`, `reached`, `adds` | `body`, `take`, `absorb`, `lent_key`, `per_instance`, `dom_row`, `expr`, the domain refusal; `adds` also `sets.rs` |
| Instance table | `keys`, `index`, `calls`, `asks`, `shown` | `intern`, `key` (`Target::Inst`), `via::placed`, `per_instance`, `trace_instances` (writes `shown`) |
| Context copies (R08.2.13) | `made_by`, `asker`, `asked` | `per_instance`, `grows` |
| Shapes | `structs`, `sums` | `ty` (writes), `parts`, `holds_fn` |
| Set fixpoint | `fix`, `held_itself` (a latch: set with `SELF_HOLDING`, never reset; stops every later grow) | `sets.rs` |
| Set-read session | `growing`, `gathering`, `nest`, `lookup` | `sets.rs` only; balanced, empty between reads |
| Globals and consts | `globals`, `consts`, `tops`, `const_rows`, `const_reads` | `consts.rs` (`konst` writes `globals` mid-instance), `numbered`, `place_ty`, `trace_instances` |
| Memos | `named` (+ `named_busy`), `captures_busy` (the `Ty::Lent` arm only) | `params_named`, `ty` |
| Instance being made | `linking`, `cur`, `sites`, `site`, `frame` | `instance`, `place_ty`, `intern`, `per_instance` |
| Outcome | `errors` (read by `ty` to dedupe), `growth` (read by `grows` to dedupe) | many writers, read once in `link` |

`link()` today: globals typed (interning their instances), `Main` interned, the job's other
roots (`Roots.called`: a session's closed fns, `RootSet::Callable`; none for a run, the judge or
C++, decision 810) interned with their own sets, the worklist (per key: body or `unlowered`, per-decl `LIMIT`,
domain-type-arg refusal, `reach_consts`, `instance`), the trace wave (only with events), the
second loop (section 1), then const initializers, `Program`, `via::placed`, `number_origins`,
`thread_values`, `check_finite`.

After link, `number_origins`, `thread_values` (+ `own_place`, `Rw`, `hand_events`) and
`check_finite` work on `Program` and the set of program fns from `Inputs`, sharing no state with
`Link`.

## 4. Order against the ownership lent-facts step

The ownership step that makes lent parts facts of a body (ownership.md 3d; its design and
migration row are being written as `plan/next/design/own-lent.md`, and C4 waits for both) deletes `CTy::Lent`, `Ty::Lent`, `FuncKey::Lent`,
`lent_copy` and `lent_slot`. In this crate,
`git grep -nE 'CTy::Lent|Ty::Lent|FuncKey::Lent|lent_copy|lent_slot|unlent|lent_key|through_lent|EK::Lent' crates/cpl-link`
finds 44 lines in 7 files today (`lib.rs` 27, `reach.rs` 5, `rows.rs` 5, `events.rs` 3, `share.rs` 2,
`consts.rs` 1, `log.rs` 1).

- C1–C3 and C5 move those lines unchanged; they may land before the ownership step, but only
  while no open ownership branch touches `cpl-link` (ask the lead).
- **C4 starts when
  `git grep -nE 'CTy::Lent|Ty::Lent|FuncKey::Lent|lent_copy|lent_slot|unlent' crates/cpl-link crates/cpl-ir/src`
  is empty.** C4 rewrites the functions the ownership step edits.

## 5. Target shape

### 5.1 Modules

```text
src/lib.rs        crate doc (contract 5, this module map), pub API: link, Inputs, Roots,
                  re-exports. `link` is: Linker::new, seed, closed, make_all, finish. <= 120 lines.
src/linker.rs     Linker (5.2): phases, make_one, merge, intern, growth dedupe,
                  trace_instances (runs on a Typer).
src/taken.rs      Taken: bodies link took beyond the program's lowering (was the RefCells);
                  body, take, absorb, dom_row, adds (read by sets.rs: Typer code).
src/table.rs      data only: Instances { keys, index, calls, asks, shown }, Copies { made_by,
                  asker, asked } with copy_of (read through the view).
src/shapes.rs     Shapes { structs, sums }: get, add, parts, holds_fn.
src/globals.rs    Globals { types, rows, by_const, by_top } (was consts/tops/const_rows +
                  globals; const_reads is in Caches, 5.2); init_consts.
src/make/mod.rs   Typer and Maker (5.3); Made; instance, block, arg.
src/make/expr.rs  expr, one arm per EK kind; any arm over 25 lines is its own fn here.
src/make/types.rs targ, ty, place (place and numbered merged at C4), place_ty, fit_cty,
                  ret_sets_in, value_only.
src/make/calls.rs fnref, clo, key, target, per_instance (5.3), params_named (+ its helper taking
                  the busy set, over cache.named), Named.
src/make/traits.rs chosen, has_bound, trait_key, trait_key_of.
src/make/consts.rs reach_consts, konst (Maker methods: they call ty and body).
src/make/rows.rs  (moved rows.rs) row trait reads and updates.
src/make/checks.rs (moved checks.rs).
src/sets.rs       unchanged algorithm; Fixpoint (with held_itself) is a cache; SetReads moves
                  onto the Typer.
src/values.rs     thread_values split into Uses (the visitor), needs, hidden, rewrite; own_place;
                  Rw (no_source a plain field, &mut self); hand_events. Takes &mut Program.
src/finite.rs     check_finite.
src/reach.rs      Reachable, NoBodies, Reach/Via/Reached, join_adds: data and trait only.
free fns          in_copy, with_ret_sets (make/calls.rs): they read no state.
canon.rs, events.rs, share.rs, via.rs, origins.rs, inputs.rs, log.rs: unchanged.
```

Each file stays under the default file-lines cap and each fn under the default fn-lines cap.
Every commit runs `cargo xtask arch --fix`, which lowers its own rows and regenerates
`forms.toml`'s `lower` cells. After C5 the only `cpl-link` rows left are `hash-order`,
`wildcard-arms` (at measured counts) and the fn-lines rows of `canon.rs::canon_block` and
`events.rs::block`.

### 5.2 `Linker`: what the whole program has so far

```rust
pub(crate) struct Linker<'a> {
    v: Inputs<'a>,                 // d, trace, fns (Generics), bodies, structs
    top: Arc<Reached>,
    cache: Caches,                 // what a Maker may write: exactly the future p1.9 queries
    table: Instances,              // table.rs
    copies: Copies,                // table.rs
    globals: Globals,              // globals.rs
    made_per_decl: HashMap<Option<FnId>, usize>, // the LIMIT count, keyed as today: lambdas,
                                   // consts and Main share None (was a local in link())
    errors: Vec<Msg>,
    growth: Vec<Growth>,
}

pub(crate) struct Caches {
    taken: Taken,                  // -> body queries
    fix: Fixpoint,                 // -> grown(job, Grown), C7
    shapes: Shapes,                // -> shape(CTy), C8
    named: HashMap<FuncKey, BTreeSet<usize>>,
    const_reads: HashMap<FuncKey, BTreeSet<ItemNo>>,
}
```

- `Taken::body(&mut self, v: &Inputs, k: &FuncKey) -> Option<Body<'a>>`, `take`, `absorb` take
  `&mut self`. `Body::Made` holds `Arc<Func<Ty>>`. `Body<'a>` borrows only from `Inputs<'a>` or
  owns an `Arc`, so holding one never borrows the `Linker`.
- Phases, in order inside `link`: `new(v)`; `seed(roots)` types the globals on a Typer, then
  interns `Main` (numbering unchanged from today); `closed(roots)`; `make_all(events)`;
  `finish(events) -> (Program, Vec<Reach>)`, which runs `via::placed`.
- `make_all` is the only loop: for `n` in order, `make_one(n)`; then, with events and only while
  `errors` and `growth` are empty (today's condition, `lib.rs` ~456), the trace wave and the loop
  again. `make_one(&mut self, n) -> Step` does: body lookup (`unlowered`
  error), the per-decl `LIMIT`, the domain-type-arg refusal, then
  `Maker::of(self, key, n, &body).make(&body)` and `merge(n, made)`. `Step` is `Made` or `Stop`.
- **Intended change 1:** the first `Stop` ends instance making and skips the trace wave. After
  an `unlowered` or domain-type-arg error, no further instance is made and no error is repeated.
  C5 adds `core-08/fn-given-its-own-domain-is-refused.cp` (the `DomainTypeArg { domain: Some }`
  text exactly once, no other diagnostic) and the unit test `unlowered_key_is_reported_once`,
  both recorded against the parent first so the commit shows the change.
- `merge(&mut self, n, m: Made)`: for each `(key, site)` in `m.calls` in order, `intern`,
  rewriting every `Target::Inst(local)` in `m.func` to the global number (no other field holds
  an instance number); records calls and asks under `n`; writes `m.copies` into `asked`,
  `asker` and `made_by` in order; adds each of `m.growth` once; pushes each new const's type and
  row in order, asserting the slot equals the one the Maker wrote; appends `m.errors` in order,
  only the internal message `ty` deduplicates today (`lib.rs` ~739) going through `error_once`.
  Numbering is therefore: wave, then asker number, then first use within the asker: today's
  order, provided `Made.calls` keeps every intern in order, including `set()`'s set members
  (`sets.rs` ~96-101) and const initializer keys.
- `Fixpoint` holds `held_itself`: after a self-holding set, link grows no set again.
- **At C3 (interim until C4):** the instance being made is one `Making` field on the `Linker`:
  `key` (was `linking`), `cur`, `sites`, `site`, `frame`, `reads: SetReads` (`growing`,
  `gathering`, `nest`, `lookup`), `named_busy`, `captures_busy`. Methods that touch only it
  (`start`, `at`, and `SetReads`'s `note`, `read_targs`, `reads_so_far`, `held_nothing`) are its
  own. C4 splits it into `Typer` and `Maker` (5.3) and deletes `captures_busy` with the
  `Ty::Lent` arm.

### 5.3 `Typer` and `Maker`: one computation's working state

```rust
pub(crate) struct Typer<'l, 'a> {
    l: LinkerView<'l, 'a>,         // read-only: v, top, table lookups, globals' types
    cache: &'l mut Caches,         // borrowed disjointly from the Linker for the compute
    reads: SetReads,               // growing, gathering, nest, lookup
    out: Made,
}

pub(crate) struct Maker<'l, 'a> {
    t: Typer<'l, 'a>,
    key: FuncKey,                  // was `linking`
    sites: Vec<SourceId>,
    site: Option<SourceId>,
    frame: Vec<CTy>,
}

pub(crate) struct Made {
    func: Option<Func<CTy>>,       // None for a Typer's work
    calls: Vec<(InstKey, Option<SourceId>)>,     // each key once, at its first site, in first-use
                                   // order; Target::Inst(j) indexes it (via::placed uses only
                                   // the first edge per caller and callee)
    asks: Vec<((FnId, Vec<Ty>), Option<SourceId>)>,
    consts: Vec<(ItemNo, CTy, GlobalRow, bool)>, // new consts in first-read order: type, row,
                                   // has an initializer
    copies: Vec<((FnId, Vec<Ty>), Option<CtxId>)>, // asks this computation took; read before
                                   // view.copies, so an ask is taken once
    growth: Vec<Growth>,
    errors: Vec<Msg>,
}
```

- The Typer owns type and set evaluation: `ty`, `targ`, `set`/`set_of`, `clo`, `fnref`, `key`,
  `trait_key`. The Maker adds the instance: `instance`, `block`, `expr`, `place`.
- `Typer::finish(self) -> Made` and `Maker::make(self, ..) -> Made` assert (always on; one length
  check) that `reads` is empty: no set read is open across a computation (I4).
- `Linker` is split for the compute with a disjoint borrow: `let (l, cache) = linker.split();`
  where `split(&mut self) -> (LinkerView<'_, 'a>, &mut Caches)` and `LinkerView { v: &Inputs,
  top: &Arc<Reached>, table: &Instances, copies: &Copies, globals: &Globals }` borrows every
  field but `cache`, so the borrow checker accepts both at once.
- Program-level work (globals' types, a session's closed roots' sets, the trace wave) runs on a Typer whose
  `Made` is merged under instance 0, today's starting `cur` (`lib.rs` ~305). That is `Main` only
  when typing the globals interned nothing; `seed` merges its `Made` before interning `Main`.
- A Maker writes the j-th new const as `Place::Global(view.globals.types.len() + j)` (true while
  merges run in order; C9 renumbers globals as it does `Target::Inst`). `Place::Named` never
  reaches the linked stage (it is `NoNamed` there).
- `per_instance` (Maker) checks growth as today, before asking for the copy, along `view.copies`
  plus this computation's own `Made.copies`; a growing ask calls the `Decl` key, as today, and
  records the `Growth` in `Made.growth`. `absorb` stays at ask time, in the Maker, into
  `cache.taken`. db.md 5c's "growth checked in link before a key is asked" is C9's change,
  declared there with its same-ir list.
- `Caches` fields are `pub(crate)`; the other `Linker` fields are private to `linker.rs`.
- **Intended change 2:** `reach_consts` runs on the reading instance's own Maker, so a const's
  initializer is attributed to the body that reads it (today: to the previous instance), and
  the trace wave runs on a Typer (today: the last instance's state). These show only in `Vec<Reach>`/`Via` and growth chains; 7.1 compares those and each commit
  body lists the cases that differ.
- No `named_busy`/`captures_busy` on the Maker: `params_named`'s busy set is a parameter of its
  helper, and `captures_busy` goes with the `Ty::Lent` arm.

### 5.4 What does not change

The set algorithm, canonicalization, events, shares, via, origins, the `Reachable`/`Generics`/
`LinkInputs` traits, every type in `cpl_ir::prog`, and `link`'s signature.

## 6. Commits, in order, each green on its own

| # | Subject | What |
|---|---|---|
| C0 | `tools: add a same-ir xtask command` | 7.1's checker and `cpl-dev emitted FILE [--events]`; the `refactor.same-ir` row in `plan/next/checks.toml` (below); `core-08/walk-of-a-field-that-grows-is-e0319.cp`; `link_never_runs_on_a_program_with_errors`; the gap.md rows of section 2 |
| C1 | `codegen(link): move the passes over a linked program out of lib.rs` | `values.rs`, `finite.rs`; `thread_values`'s nested `uses` becomes `Uses`; `Rw::no_source` a plain field |
| C2 | `codegen(link): hold taken bodies without cells` | `Taken`; `body`/`take`/`absorb`/`adds`/`lent_key` take `&mut self`; `Rc` -> `Arc`; `arch.no-cell` check and `[no-cell]` section; `Send + Sync` assertion |
| C3 | `codegen(link): group link's state by what owns it` | `Linker`, `Caches`, `Instances`, `Copies`, `Shapes`, `Globals`; `table.rs`, `shapes.rs`, `globals.rs`; fields private |
| C5 | `codegen(link): run link as named phases with one loop` | `new`/`seed`/`closed`/`make_all`/`finish`, `make_one`; second loop deleted (intended change 1); `make_one` calls today's `instance` on the `Linker`, which C4 replaces with `Maker::of(..).make` and `merge` |
| — | wait for the section 4 gate | |
| C4 | `codegen(link): make each instance as a value merged by the linker` | `Typer`, `Maker`, `Made`, `merge`; `make/*`; `place`/`numbered` merged (intended change 2) |
| C7 | `codegen(link): grow sets as fixpoint queries` | `grown(job, Grown)` on `Query::bottom`; `Fixpoint` deleted |
| C8 | `codegen(link): look up shapes and context copies as queries` | `shape(CTy)`, `copy_of(job, FnId, targs)`; `Made` gains `shapes: Vec<CTy>`, so every computation that meets a shape lists its keys (today only the first; declared with its same-ir list) |
| C9 | `codegen(link): make instances as queries in waves` | `instance(job, InstKey) -> Made` through `Db::get`; waves through `Db::each`; exit `case.parallel-agree` and same-ir 0 differences |

C7–C9 close p1.9's link row and follow db.md 5c exactly; each gets the same proof (7).

```toml
[[check]]
id = "refactor.same-ir"
step = "p1.9"
tier = "local"
oracle = "diagnostics, emitted() plain and with events, and link's sorted Reach list are byte-identical to <rev> on every conformance case, driver program and corpus problem; the head run twice agrees with itself"
built = true
run = "cargo xtask same-ir"
```

## 7. Proof

### 7.1 `refactor.same-ir`

`cargo xtask same-ir <rev>` builds `cpl-dev` at `<rev>` (in one checkout,
`target/same-ir/tree`, sharing the target dir so only changed crates rebuild) and at the checkout.
For every case in `spec/conformance`, `crates/cpl-driver/tests/programs` and `corpus/problems`
it compares: the diagnostics with `Msg.origin` masked (it is `#[track_caller]` and moves with
code); `Program::emitted()` built with events off and on (instances, canonical, optimized,
sorted tables, main, globals, origins, errors, lines, limits, C++); and link's `Vec<Reach>`
sorted with `cmp_in`. Its generic stage compares every lowering answer in full (lower.md 7.1)
over the cases and std's bodies, and with `--mutants` over the recovery mutants and prefixes
too. Each `cpl-dev emitted --batch LIST --digest` run loads std once and writes one digest per
listed file, keyed by path; shards run in parallel and a file whose digests differ is run alone
to print its first differing line. The base `cpl-dev` is cached at
`target/frozen/<rev>/` (a cold build is far over 3 minutes). It runs the head twice and reports a case whose two head runs differ as
`nondeterministic`, apart from base/head differences. It prints the first differing line per
case and exits 1 on any difference.

- `<rev>` is always the commit's parent, never the series base (the ownership step lands
  between).
- C0 includes a self-test: `same-ir` against a commit with a known IR change reports at least
  one difference.
- Coverage per commit, measured head against head on 4 cores (a CI runner's size): cases, std
  and all 48,816 mutants and prefixes take 106 min (394 CPU-min), cases and std alone 25 min
  (90 CPU-min). Both are over the 10 minutes that would run everything on every commit, so
  every C commit runs cases and std, and C0 and C5 add `--mutants`.
- It runs in the background on copied binaries (AGENTS.md). Each commit body records
  `same-ir <parent>: D differences over N cases`, D = 0 except the intended changes, each listed.

### 7.2 Gates per commit

`cargo fmt --all`, `cargo xtask arch`, `cargo xtask check`, `cargo nextest run -p cpl-link -p
cpl-driver`, and as the quick local gate `cargo xtask cases core std next traits` (an id
substring filter: it skips `ownership`, `diagnostics`, `matrix` and others). In the background:
`same-ir`, `cargo xtask work` (`counter.instances`), and for C2/C4/C5/C9 `cargo xtask full`.

### 7.3 Invariants

- I1 every output of link identical to the parent's except the listed intended changes (7.1).
- I2 the status ledger identical, C++ included: CI's `cases.conformance` (`cargo xtask cases
  --cxx`) on each commit's tip, or `cargo xtask full` in the background; the commit body names
  the run.
- I3 `cpl-link` has no `Rc`, `Weak`, `Cell`, `RefCell`, `OnceCell`, `UnsafeCell`,
  `thread_local!` or `static mut` (`arch.no-cell`, from C2).
- I4 no set read is open when a computation ends (always-on assertion, from C4).
- I5 nothing in `make/` writes `Linker` state outside `Caches`; it holds a `LinkerView` and `&mut Caches` only, so the
  compiler enforces it (from C4).

## 8. Rejected alternatives

- **Split by concern into files (sets, instances, consts):** those files already exist; the
  debt is the shared 42-field state, which a file split keeps.
- **A `Maker` holding `&mut Linker` (rev 1):** works today, but writes instance numbers into the
  IR and program state from inside the compute, which p1.9's `instance` query cannot do.
- **Go straight to per-instance queries:** C7–C9 do exactly that, after C0–C5 make it a move
  rather than a rewrite; doing it first would mix behavior-preserving moves with the new
  numbering and leave no clean same-ir baseline.
- **Keep the cells inside a smaller struct:** p1.9 forbids them; removing them costs five
  signatures whose callers already take `&mut self`.
- **A `Pass` trait for the post-link passes:** three functions over `Program`; a trait adds
  nothing.
- **Converting `HashMap`s to ordered maps now:** `InstKey`/`CTy` order needs `cmp_in` with the
  declarations; a separate change with its own same-ir proof. The count may only fall here.
- **One type for program-level and instance work (rev 1's `Making::program()`):** hid that
  program-level calls counted as main's; the Typer makes the attribution explicit.
