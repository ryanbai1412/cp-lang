# Design: the lower crate's shape (cpl-lower)

Status: proposed, 2026-12-03. Owner: the lead session. Implementers build exactly this; a change
to it is an edit to this doc first, reviewed like the original. Companion: `link.md` (shares
the `refactor.same-ir` proof).

## 1. What this is and why now

`cpl-lower` is contract 4: typed tree -> generic IR, with no inference, no solver and no lookup
(`src/lib.rs` crate doc). The stage boundary is right. The shape is not:

- `src/lib.rs` is 1807 lines (allowance 1825); `expr` is 510 lines, `stmt` 280, `lambda` 160,
  `lower` 100 (`arch-allow.toml`).
- One `Lw<'a>` of 30 fields mixes three lifetimes of state: what the whole item lowering reads
  and produces, the frame of the fn being lowered, and the lambda nesting around it.
- Entering a lambda (`lambda`, ~1609-1697) and a test case (`TStmt::Cases`, ~1472-1487) saves and
  restores the frame by hand, field by field, with `mem::take`/`mem::replace`: `locals`,
  `by_addr`, `remap`, `ret`, `in_main`, `key`, `sites`/`origins`, `off`. A field added to the
  frame and forgotten in one of those places leaks the inner fn's state into the outer one,
  silently. That is the durability bug this design removes.
- `forms.toml` (ir.md 10) records, per surface form and IR node, the files that lower it. Today
  almost every row's `lower` cell is `crates/cpl-lower/src/lib.rs` (plus link's lib.rs), so the
  manifest says nothing about where a form is lowered.

## 2. Requirements it serves

| Requirement | Mechanism | Proof |
|---|---|---|
| Programs mean what the spec says on every backend | behavior-preserving: generic IR byte-identical | `refactor.same-ir` (link.md 7.1) extended to the generic stage (7.1 here) |
| Broken code still lowers: an error-typed node traps where it runs, never panics (contract 4, `TK::Error` arm) | the `TK::Error` arm and `Unbuilt` errors move unchanged; no new `unwrap` on checker output | recovery mutants (`cpl-cases-bin::recovery_mutants`), `diagnostics` cases |
| A form's places are a table, not memory (ir.md 10, D1) | one module per form family (5.1), so `forms.toml`'s generated `lower` cells name one focused file | `forms.sync`; commit L6 reports the rows whose `lower` cell names `cpl-lower/src/lib.rs`: 0 |
| Per-item lowering stays a per-item query (db.md) | `lower`/`lower_copy` signatures unchanged; no state outlives one call | driver tests; same-ir |
| Frame state never leaks between nested fns | one `Frame` value swapped whole by `Lw::nested` (5.2) | the type system (fields are private to `frame.rs`); a debug assertion that `nested` restores the outer frame's `key` |
| No wildcard arms on IR/AST enums (ir.md 10) | moved matches keep their explicit arms; `wildcard-arms` count may only fall | `cargo xtask arch` |

## 3. Order against other lanes

- **2b.2:** lower has no `Ty::Lent`/`FuncKey::Lent` sites. Two places touch lends: `Lw::globals`
  ("a lent mark added where one is bound to a value that lends") and `TStmt::LendOut`. Lower's
  commits may land before or after 2b.2; whichever lands second rebases those two places.
- **link:** independent files. `same-ir` (link.md C0) is built once by whichever lane lands
  first; the other uses it.
- **checker redesign:** the typed tree (`TExpr`/`TStmt`) is lower's input. This design keeps
  every `TK`/`TS` arm one call into a family module, so a future typed-tree change edits one
  family file, not a 500-line match.

## 4. Current state, by evidence

`Lw<'a>` fields (lib.rs 29-88):

| Lifetime | Fields |
|---|---|
| Inputs, fixed for the call | `items`, `checked`, `infos`, `rows`, `lines` |
| Outputs of the whole call | `intrinsic_values`, `globals`, `lambdas`, `errors`, `case` |
| Frame of the fn being lowered | `locals`, `fn_locals`, `tnames`, `ttemps`, `mut_locals`, `var_locals`, `remap`, `by_addr`, `ret`, `key`, `off`, `in_main`, `made`, `sites`, `origins`, `kept` |
| Nesting around it | `selves`, `group_free`, `guards` |

`fn_locals`, `tnames`, `ttemps`, `mut_locals` and `var_locals` are the checker's numbering of the
enclosing fn and are deliberately **not** reset by a lambda ("A lambda's body binds these
numbers too"); `locals`, `by_addr`, `remap`, `ret`, `in_main`, `key`, `sites`, `origins` are.
So the frame is two parts, and the design names them.

## 5. Target shape

### 5.1 Modules

```text
src/lib.rs      crate doc (contract 4, module map), pub API: lower, lower_copy, ItemIn, Lowered,
                LowerInputs, fields, re-exports; start/finish. <= 250 lines.
src/frame.rs    Frame, Numbering, Lw::nested (5.2); temp, var, bind; names, vars, temps.
src/sites.rs    take_sites, swap_sites (deleted: nested owns it), site, user, line, nowhere,
                fresh_sites.
src/place.rs    place, spill, effect, seq, seq_by, operand, args, is_place; TK place arms.
src/expr.rs     expr: the one match over TK, each arm a call or a one-line `mk(..)`; literals;
                TK::Error; Inject/Elem/Widen/Owned; held, returned.
src/call.rs     TK::Call, CallTrait, CallValue, FnItem; Variant, Tag.
src/build.rs    make_struct, TK::Struct, TK::Pack.
src/ops.rs      Bin (And/Or lazy, arithmetic with checks), Cmp, Not, Neg, CharOf, CodeOf, ToU64,
                ToI128; divided_or_0, out_of_range, keeps.
src/dom_ops.rs  DomLen, TypeValue, DomCounted, HasBound, Ordinal, DomOrd, DomFrom, CutOrd,
                DomHas, DomNth, ReadInt.
src/control.rs  If (incl. the unit-else form), Block; TStmt::While, For, Break, Continue,
                Return, Yield; writes_nothing, constant.
src/stmt.rs     stmt: the one match over TStmt; Let, Assign, Expr, Assert, Item, Checks,
                LendOut.
src/cases.rs    TStmt::Cases (a test case lowered on its own frame through Lw::nested).
src/lambda.rs   lambda, TK::Itself, TK::Lambda, Cap; uses captures.rs.
captures.rs, cond.rs, doms.rs, intrinsic.rs, konst.rs, region.rs, show.rs: unchanged.
```

Every file under the default file-lines cap, every fn under the default fn-lines cap; any
arm over 25 lines is its own fn in its family file. L6 deletes every `cpl-lower` row in
`arch-allow.toml` except counted rows that drop to measured.

### 5.2 State

```rust
struct Lw<'a> {
    // inputs
    items: &'a dyn Signatures, checked: &'a dyn Fn(FnId) -> bool,
    infos: &'a HashMap<LambdaId, LambdaInfo>, rows: &'a [Local], lines: &'a dyn Lines,
    // outputs
    out: Out,               // intrinsic_values, globals, lambdas, errors, case
    // the enclosing fn's numbering, shared by its lambdas
    num: Numbering,         // fn_locals, tnames, ttemps, mut_locals, var_locals
    // the fn or lambda being lowered now
    f: Frame,               // locals, remap, by_addr, ret, key, off, in_main, made, sites, origins, kept
    // around it
    nest: Nest,             // selves, group_free, guards
}

impl Lw<'_> {
    /// Lowers `body` on `inner`, then puts the outer frame back; returns the inner frame done.
    fn nested<T>(&mut self, inner: Frame, body: impl FnOnce(&mut Self) -> T) -> (T, Frame);
}
```

- `lambda` and `Cases` build their inner `Frame` (lambda: captures then params as locals, its
  remap, `ret = info.ret`; case: `key = FuncKey::Case`, fresh sites, same `off`) and call
  `nested`. No other code assigns `self.f` wholesale.
- Which fields go in `Frame` vs `Numbering` is exactly section 4's split; an implementer who
  finds a field that a lambda today both resets and keeps stops and reports it.
- `kept` and `off` are in `Frame` because `TStmt::Checks` and `TStmt::Item` set them for the code
  that follows inside the current fn; today a lambda does not restore them. **This is checked,
  not assumed:** L1 first adds a debug assertion that `kept`/`off` are equal before and after a
  lambda on the corpus; if any case differs, the lead decides before L1 lands.

## 6. Commits, in order, each green on its own

| # | Subject | What |
|---|---|---|
| L0 | (link.md C0) `tools: add cargo xtask same-ir <rev>` | if not on main yet; plus 7.1's generic stage |
| L1 | `codegen(lower): hold a fn's frame in one value, swapped whole` | `Frame`, `Numbering`, `Nest`, `Out`, `nested`; `lambda` and `Cases` use it; `frame.rs` |
| L2 | `codegen(lower): move sites and places out of lib.rs` | `sites.rs`, `place.rs`, `build.rs` |
| L3 | `codegen(lower): lower each expression family in its own module` | `expr.rs` dispatch, `call.rs`, `ops.rs`, `dom_ops.rs` |
| L4 | `codegen(lower): lower statements and control flow apart` | `stmt.rs`, `control.rs`, `cases.rs` |
| L5 | `codegen(lower): lift lambdas in lambda.rs` | `lambda.rs` |
| L6 | `codegen(lower): drop the allowances the split paid off` | arch-allow rows, `cargo xtask arch --fix` for `forms.toml`, crate doc map |

Every commit runs `cargo xtask arch --fix` so `forms.toml`'s generated cells follow the moves.

## 7. Proof

### 7.1 Same IR

`same-ir` (link.md 7.1) also compares, per case, the generic IR of every item as the driver's
lowering query answers it (`cargo xtask query FILE <lowering query>` as JSON lines). Each L1-L6
commit body records `same-ir <base>: 0 differences over N cases`.

### 7.2 Gates per commit

`cargo fmt --all`, `cargo xtask arch`, `cargo xtask check`, `cargo nextest run -p cpl-lower -p
cpl-driver`, `cargo xtask cases core std next traits diagnostics`, the recovery mutants, and
`same-ir`. No status row moves; no `arch-allow.toml` count rises.

## 8. Rejected alternatives

- **A table of per-form lowering functions (`HashMap<NodeKind, fn>` or a trait per form):** the
  typed tree is a closed enum; a `match` is checked for exhaustiveness and a table is not.
- **Desugaring in syntax:** rejected by syntax.md; check and decls read the source forms.
- **Splitting by line count:** gives files that still share every field; the frame bug stays.
- **Merging `Numbering` into `Frame`:** would reset the enclosing fn's numbering inside lambdas,
  which lowering relies on not doing (section 4).

## 9. Open questions for reviewers

1. Is `Nest` (selves, group_free, guards) one concern, or should `guards` be a parameter of the
   bound-test branch lowering instead of state?
2. Should `same-ir`'s generic comparison name the exact query now (the implementer must not
   pick)?
