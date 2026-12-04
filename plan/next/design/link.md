# Design: the link crate's shape (cpl-link)

Status: proposed, 2026-12-03. Owner: the lead session. Implementers build exactly this; a change
to it is an edit to this doc first, reviewed like the original.

## 1. What this is and why now

`cpl-link` is contract 5 (`plan/next/architecture.md`): generic IR -> one `Program` of
instances, function-value sets closed, the representation of each slot chosen. Its algorithm is
right and its outputs pass every backend comparison. Its shape is not year-grade:

- `src/lib.rs` is 1948 lines (allowance 1950). `link()` is 230 lines, `thread_values` 180,
  `ty` 140, `expr` 110, `uses` 90 (`arch-allow.toml` fn-lines).
- One `Link<'a>` struct of 44 fields, built in one literal, holds five unrelated kinds of state:
  inputs, the bodies reached so far, the instance table, the set fixpoint, and the working state
  of the one instance being made. Every method sees all of it.
- Seven `RefCell`s and one `Rc` exist only because `body(&self)` mutates the reached-bodies
  cache from `&self` methods.
- The per-instance loop in `link()` is written twice (the worklist and "instances made while
  typing the globals"), already diverging: only the first checks `LIMIT` per key and refuses a
  domain type argument.

This doc is **not** a file split. `plan/next/design/db.md` 5c already fixes where link is going
(p1.9): each instance its own query, the program-level linker numbering waves, `grown` sets as
fixpoint queries, no `Rc`/`RefCell` in layer crates. Any split that does not cut along the
instance / program line is redone in p1.9. So this refactor is db.md 5c step (3) done now, plus
the cleanups that make step (4) and (5) small: it ends with a `Linker` (program state) and a
`Maker` (one instance's working state), and every function lives on the side whose state it
uses.

## 2. Requirements it serves

| Requirement | Mechanism here | Proof |
|---|---|---|
| Programs run the same on interp, engine and C++ (backends.md 4a) | behavior-preserving: linked IR byte-identical | `refactor.same-ir` (7.1) on every conformance case; status ledger incl. `--cxx` |
| Run/build latency after an edit depends on per-instance caching (db.md 190) | `Maker` is exactly the future `instance(job, InstKey)` compute: its inputs are its key and `&Linker` reads | 5.2's read list; p1.9 step (5) only moves `Maker::make` behind `Db::get` |
| Parallel front end, verdicts equal at 1 and N threads (p1.9, `case.parallel-agree`) | no `Rc`/`RefCell`/`Cell` in `cpl-link`; one instance's working state is local to its `Maker` | counted arch rule `no-cell` at 0 for `cpl-link` (C2) |
| Link chooses representations and never rejects, except its closed error list with the user's call chain (ir.md 5a) | `Copies` keeps the asker chain unchanged; `Outcome` is the only place errors and growth are pushed | existing growth/walk cases (`core-*/…grows…`, `std-graph` walks) unchanged |
| Deterministic output (arch.purity) | no new hash-ordered iteration; moved code keeps its order; `hash-order` count may only fall | `cargo xtask arch` |
| Broken and incomplete code | out of scope by contract: link runs only on programs that checked with no errors; the editor never runs it | `cpl-api` never calls `cpl_link::link` (grep test in C6) |

## 3. Current state, by evidence

`Link<'a>`'s fields and who uses them (from `grep self.<field>` per file):

| Group | Fields | Used by |
|---|---|---|
| Inputs | `d`, `trace`, `structs_in`, `generic`, `bodies`, `top` | everywhere |
| Reached bodies (all `RefCell`) | `domains`, `made` (`Rc<Func<Ty>>`), `asked_bodies`, `reached`, `adds` | `body`, `take`, `absorb`, `lent_key`, `per_instance`, `adds` |
| Instance table | `keys`, `index`, `calls`, `asks` | `intern`, `key` (`Target::Inst`), `via::placed`, `per_instance` |
| Context copies (R08.2.13) | `made_by`, `asker`, `asked` | `per_instance`, `grows` |
| Shapes | `structs`, `sums` | `ty`, `parts`, `holds_fn` |
| Set fixpoint | `fix` | `sets.rs` only |
| Set-read session | `growing`, `gathering`, `nest`, `lookup`, `held_itself` | `sets.rs` only; empty between reads |
| Consts | `consts`, `tops`, `const_rows`, `const_reads` | `consts.rs`, `numbered`, `link` |
| Memos | `named` (`params_named`), `named_busy`, `captures_busy` | `params_named`, captures |
| Instance being made | `linking`, `cur`, `sites`, `site`, `frame` | `instance`, `place_ty`, `intern`, `per_instance` |
| Outcome | `errors`, `growth`, `globals`, `shown` | pushed from many places, read once in `link` |

`link()` runs five phases in one body: seed (top level and root bodies taken), globals typed,
closed fns interned with their own grown sets, the worklist (with the trace wave: once every
instance is made, `trace_instances` interns the trace role's instances and the loop runs again),
and finish (const initializers, `Program` assembled, `number_origins`, `thread_values`,
`check_finite`).

After link, three passes work on `Program` alone and share no state with `Link`:
`thread_values` + `own_place` + `Rw` + `hand_events` (domain sizes handed as hidden params) and
`check_finite`.

## 4. Order against ownership 2b.2

2b.2 (ownership.md 3d) deletes `CTy::Lent`, `Ty::Lent`, `FuncKey::Lent` and `lent_copy`. In this
crate that is 38 sites: `lent_key`, `place`'s lent-slot reads, `ty`'s `Ty::Lent` arm, `expr`'s
`EK::Lent` arms and the final retyping, `rows::through_lent`, `fit_cty`/`ret_sets_in`/`Named`
arms, `share.rs`, `events.rs`, `log.rs`, every `.unlent()`.

- C1–C3 below touch none of those lines except moving them unchanged; they may land before 2b.2.
- C4 (the `Maker` move) rewrites the same functions 2b.2 edits. **C4 starts only after 2b.2's
  link commit is on main.** Doing it the other way round makes 2b.2 port every lent line into
  the new modules for nothing.
- After 2b.2, `Making::frame` no longer needs lent captures (`instance`'s `lent_caps`), and
  `place`/`numbered` collapse to one function; C4 does that collapse.

## 5. Target shape

### 5.1 Modules

```text
src/lib.rs        crate doc (contract 5, the module map below), pub API: link, Inputs, Roots,
                  re-exports. No logic beyond `link`, which is: Linker::new, seed, closed,
                  make_all, finish. <= 120 lines.
src/linker.rs     Linker: program-level state (5.2) and its phases; make_one (the one loop body).
src/bodies.rs     Reaches: bodies link took beyond the program's lowering (was the RefCells).
src/table.rs      Instances (keys, index, calls, asks) and intern; Copies (made_by, asker,
                  asked) with per_instance and grows (moved from reach.rs).
src/make/mod.rs   Maker: one instance's working state (5.3); instance, block, arg.
src/make/expr.rs  expr, one arm per EK kind; any arm over 25 lines is its own fn here.
src/make/types.rs targ, ty, place, place_ty, parts, holds_fn, fit_cty, ret_sets_in, value_only.
src/make/calls.rs fnref, clo, key, target, in_copy, with_ret_sets, adds, params_named + Named.
src/make/traits.rs chosen, dom_row, has_bound, trait_key, trait_key_of.
src/make/rows.rs  (moved rows.rs) row trait reads and updates.
src/make/checks.rs (moved checks.rs).
src/sets.rs       unchanged algorithm; Fixpoint stays on Linker, the read session (SetReads)
                  moves onto Maker.
src/consts.rs     Consts (consts, tops, const_rows, const_reads); reach_consts, konst,
                  init_consts.
src/trace.rs      trace_instances (moved from lib.rs).
src/values.rs     thread_values split into Uses (the visitor), needs, hidden, rewrite; own_place;
                  Rw; hand_events. Program-only: takes &mut Program, no Linker.
src/finite.rs     check_finite.
src/reach.rs      the Reachable trait, NoBodies, Reach/Via/Reached, join_adds (data + trait
                  only; per_instance and grows moved to table.rs, lent_key deleted by 2b.2).
canon.rs, events.rs, share.rs, via.rs, origins.rs, inputs.rs, log.rs: unchanged.
```

Each file stays under the default file-lines cap and each fn under the default fn-lines cap, so
every `cpl-link` row in `arch-allow.toml` is deleted by C6 except `hash-order` and
`wildcard-arms`, which drop to their measured counts.

### 5.2 `Linker`: what the whole program has so far

```rust
pub(crate) struct Linker<'a> {
    pub(crate) v: Inputs<'a>,            // d, trace, fns (Generics), bodies, structs
    pub(crate) top: Arc<Reached>,
    pub(crate) reaches: Reaches,          // bodies.rs
    pub(crate) table: Instances,          // table.rs
    pub(crate) copies: Copies,            // table.rs
    pub(crate) shapes: Shapes,            // structs: HashMap<CTy, Vec<CTy>>, sums: same
    pub(crate) fix: Fixpoint,             // sets.rs
    pub(crate) consts: Consts,            // consts.rs
    pub(crate) named: HashMap<FuncKey, BTreeSet<usize>>, // params_named's memo
    pub(crate) out: Outcome,              // errors, growth, globals, shown
}

pub(crate) struct Reaches {
    domains: BTreeMap<DomId, Dom>,
    made: HashMap<FuncKey, Arc<Func<Ty>>>,
    asked: HashSet<FuncKey>,
    order: Vec<Reach>,
    adds: SetAdds,
}
```

- `Linker::body(&mut self, k: &FuncKey) -> Option<Body<'a>>`, `take`, `absorb` take `&mut self`.
  `Body::Made` holds `Arc<Func<Ty>>`. `Body<'a>` borrows only from `Inputs<'a>` or owns an
  `Arc`, so holding one never borrows the `Linker`.
- Phases, each a method, in this order inside `link`: `new(v)`, `seed(roots)` (top level and
  root bodies, globals typed), `closed(roots)` (closed fns with their own sets), `make_all(events)`
  (the worklist and the trace wave), `finish(events) -> (Program, Vec<Reach>)`.
- `make_one(&mut self, n: usize) -> Step` is the one per-key body: body lookup (`unlowered`
  error), the per-decl `LIMIT` count, the domain-type-arg refusal, `reach_consts`, then
  `Maker::new(self, Making::of(key, n, &body)).make(&body)`. `Step` is `Made(Func<CTy>)` or
  `Stop`. Both former loops call it, so the second loop gains the `LIMIT` and domain checks it
  lacked today. This is the one intended behavior change; 7.1 must show no IR difference on the
  corpus, and if it does, the difference is reported to the lead before landing.

### 5.3 `Maker`: one instance's working state

```rust
pub(crate) struct Maker<'l, 'a> {
    pub(crate) l: &'l mut Linker<'a>,
    pub(crate) at: Making,
    pub(crate) reads: SetReads,                 // sets.rs: growing, gathering, nest, lookup, held_itself
    pub(crate) named_busy: HashSet<FuncKey>,
    pub(crate) captures_busy: HashSet<InstKey>,
}

pub(crate) struct Making {
    key: FuncKey,                               // was `linking`
    number: usize,                              // was `cur`
    sites: Vec<SourceId>,
    site: Option<SourceId>,
    frame: Vec<CTy>,
}
```

- `Making::program()` is the context for work outside any instance (globals' types, closed fns'
  sets, trace instances): key `Main`, number 0, no sites, empty frame. That is today's state
  before the worklist starts, so behavior is unchanged.
- `Maker::make(self, f: &Func<Ty>, env: &Env) -> Func<CTy>` is today's `instance`.
- `Maker` reads `l.v`, `l.top`, `l.shapes`, `l.consts` and the table; it writes the table
  (`intern`), `copies`, `fix`, `reaches`, `named` and `out`. Every write goes through a named
  method on the owning group (`Instances::intern`, `Outcome::error`, `Outcome::growth`), never a
  field push from `make/`. That list is the read/write set p1.9 step (5) turns into query
  dependencies.
- On drop (debug builds), `Maker` asserts `reads` is empty: no set read is left open across an
  instance boundary (invariant I4).

### 5.4 What does not change

The set algorithm (`sets.rs`), canonicalization, events, shares, via, origins, the
`Reachable`/`Generics`/`LinkInputs` traits and every type in `cpl_ir::prog`. `link`'s signature.
The driver is untouched except for `Rc` -> `Arc` if a driver type names it (none does today).

## 6. Commits, in order, each green on its own

| # | Subject | What | Lowers |
|---|---|---|---|
| C0 | `tools: add cargo xtask same-ir <rev>` | 7.1's checker, registered in `tests/suites.toml` (suite `manual`) and `plan/next/checks.toml` as `refactor.same-ir` | — |
| C1 | `codegen(link): move the passes over a linked program out of lib.rs` | `values.rs`, `finite.rs`, `trace.rs`; `thread_values`'s nested `uses`/`ex` become `Uses` with named methods; no logic change | `thread_values`, `uses` fn rows; lib.rs file row |
| C2 | `codegen(link): hold reached bodies in Reaches, without cells` | `Reaches`; `body`/`take`/`absorb`/`adds`/`lent_key` take `&mut self`; `Rc` -> `Arc`; add arch rule `no-cell` (no `RefCell`, `Cell`, `Rc` in layer crates) with today's counts per crate as allowances and `cpl-link` at 0 | — |
| C3 | `codegen(link): group link's state by what owns it` | `Linker` with `Instances`, `Copies`, `Shapes`, `Consts`, `Outcome`; `table.rs`; fields move, logic does not | — |
| — | wait for 2b.2's link commit | | |
| C4 | `codegen(link): make each instance on a Maker of its own` | `Making`, `SetReads`, `Maker`; `make/*` modules; `place`/`numbered` merged; I4 assertion | `ty`, `expr` fn rows |
| C5 | `codegen(link): run link as named phases over one make_one` | `new`/`seed`/`closed`/`make_all`/`finish`; the duplicated loop deleted | `link` fn row |
| C6 | `codegen(link): drop the allowances the split paid off` | delete/lower every `cpl-link` row in `arch-allow.toml` to measured; crate doc's module map; grep test that `cpl-api` does not depend on `cpl-link` | all |

## 7. Proof

### 7.1 `refactor.same-ir`

`cargo xtask same-ir <rev>`: builds `cpl-dev` at `<rev>` (a worktree under `target/same-ir/`) and
at the checkout, runs `dump FILE --stage raw` and `--stage canonical` on every conformance case
that reaches link on `<rev>`, in parallel, on copied binaries, and prints each case whose JSON
differs, with the first differing line. Exit 1 on any difference. It must run in the
background per AGENTS.md; its wall time goes in the C0 commit body. Every C1–C6 commit body
records `same-ir <base>: 0 differences over N cases`.

### 7.2 Gates per commit

`cargo fmt --all`, `cargo xtask arch`, `cargo xtask check`, `cargo nextest run -p cpl-link
-p cpl-driver`, `cargo xtask cases core std next traits --cxx` (C++ because link chooses slot
representations the C++ printer reads), and `same-ir`. No status row moves. No `arch-allow.toml`
count rises.

### 7.3 Invariants

- I1 linked and canonical IR identical to the base on every case (7.1).
- I2 the status ledger identical, C++ included (7.2).
- I3 `cpl-link` has no `RefCell`, `Cell` or `Rc` (arch `no-cell`, from C2).
- I4 no set read is open when a `Maker` drops (debug assertion, from C4).
- I5 nothing in `make/` pushes to `Outcome` or `Instances` fields directly (review; the fields
  are private to `linker.rs`/`table.rs`, so the compiler enforces it).

## 8. Rejected alternatives

- **Split by concern into files (sets, instances, consts):** those files already exist
  (`sets.rs`, `consts.rs`); the debt is the shared 44-field state, which a file split keeps.
- **Go straight to per-instance queries (db.md 5c steps 4–5):** needs `Db::each` and fixpoint
  `grown` queries first, and is p1.9's exit; this refactor is its prerequisite (step 3) and
  leaves step (5) a move of `Maker::make` behind `Db::get`.
- **Keep the `RefCell`s inside a smaller struct:** p1.9 forbids them in layer crates; removing
  them now costs four signatures.
- **A `Pass` trait for the post-link passes:** they are three functions over `Program` with no
  shared state; a trait adds nothing.
- **Converting `HashMap`s to ordered maps now:** `InstKey`/`CTy` order needs `cmp_in` with the
  declarations, not `Ord`; it is a separate change with its own same-ir proof. The count may
  only fall here.

## 9. Open questions for reviewers

1. Should `Shapes` (struct and sum interning) be a query keyed by `CTy` instead of program
   state? It is pure, so p1.9 can make it one; this doc keeps it on `Linker`.
2. Is `Making::program()` hiding a real distinction that should be its own type (a `Maker` with
   no instance)?
