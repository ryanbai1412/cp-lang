# How cpl-check represents failure: evidence for the checker redesign

Research only: no code changed. Repo `ryanbai1412/cp-lang` at the HEAD of the checkout. Paths are relative to the repo root.
**Fact** = read in the code, a diff, or tool output. **Inference** = my reading, marked as such.

## 0. What the design says, and the one type that carries failure

- `plan/next/design/check.md` §4c: a node that cannot be typed gets `Error`, one diagnostic at its root cause, and every consumer stays silent. `Unbuilt` is a separate code, recorded as `unbuilt`, and an internal failure becomes a `CompilerBug` diagnostic.
- `plan/next/design/editor/recovery.md` §2/§4: "Every `Ty::Error` carries its cause". E9999, and a zero-width diagnostic at offset 0 that the text there does not cause, are bugs. One diagnostic per cause.
- **Fact:** the code has one cause-less variant, `Ty::Error` (`crates/cpl-ty/src/ty.rs:208`), next to `Ty::Var(usize)` (`:207`). Nothing on `Ty::Error` says whether it means broken, unsolved, unbuilt, a wildcard, or a missing shape. `TK::Error` is the matching expression kind, and `Infer::error_node` (`crates/cpl-check/src/lib.rs:1491-1497`) builds `TK::Error : Ty::Error`. `is_error` is `shallow(t) == Ty::Error` (`lib.rs:1500`).
- **Fact:** lowering turns `TK::Error` into a runtime check, `CheckKind::Untyped`, "a part with a type error ran" (`crates/cpl-lower/src/lib.rs:~770`). This is the R0403 that bc65b7cf7 hit.

## 1. Producers

Section 1 has about 285 producing sites in `crates/cpl-check/src` (`error_node(`, `mk(TK::Error…)`, `kind: TK::Error`, `ty: Ty::Error`, `unwrap_or(Ty::Error)`, `vec![Ty::Error; n]`). The appendix lists every one with a heuristic class. The heuristic looks at the 10 lines before each site: an `Unbuilt` mention means unbuilt; `self.err*` / `errors.push` / `Msg::` / `refuse*` means a diagnostic is emitted there; `unwrap_or`/`map_or` means a fallback; anything else is inherited/ambiguous. Counts: **92 broken (diagnostic at the site), 52 unbuilt, 19 fallback, 122 inherited/ambiguous.** The heuristic is an inference; the hand-classified rows below are facts read in the code.

### 1a. Genuinely broken: a diagnostic is emitted at or just before the site
| site | why |
|---|---|
| `call.rs:140, 283, 396, 781, 929` | call shape refused (arity, unknown callee, static `new`), `self.err` first |
| `expr.rs:62, 167-189, 382, 490, 786-846` | operator, `in` or slice form refused with a diagnostic |
| `member.rs:66, 340, 429, 1073, 1108, 1269, 1355` | no member / not callable, diagnosed |
| `synth.rs:181-509` (derived/synth expansion) | missing role or field, diagnosed |
| `range.rs:611-709, 804` | range end with no `@role(endpoint)` impl, diagnosed |
| `stmt.rs:476, 491` | condition not `Bool` (R02) |
| `question.rs:98, 107, 194` | `?` with no extent, `!` on a non-optional |
| `variants.rs:76, 258, 434` | conversion / record / match refused |

### 1b. Inherited: Error because an upstream node was already an error (diagnostic exists elsewhere, the type does not say where)
| site | upstream |
|---|---|
| `call.rs:115`, `call.rs:1395` | `ArgValue::Missing`: the parser's diagnostic (comment: "one the parser found missing is already its error") |
| `stmt.rs:241` | block the parser could not read |
| `call.rs:564`, `call.rs:628`, `lib.rs:1763` | a fn refused as declared: every call of it is the error, and its bounds are not asked |
| `call.rs:335`, `member.rs:56-57`, `member.rs:1189-1190` | the receiver/callee type is already `Ty::Error` |
| `range.rs:492` | "An end that is an error node leaves the range one too" |
| `resolved.rs:379, 416` | name not found: error node recorded for the editor |
| `stmt.rs:561-562`, `stmt.rs:1115`, `pattern.rs:154-158` | names bound by a failed `let`/pattern get `Ty::Error` ("Its names are the error, so their uses say nothing more") |
| `variants.rs:518-531` | `mk(TK::Error, ty)`: **TK::Error with a non-Error type** (the arm test that is never reached) |

### 1c. Unbuilt: the feature is missing
- `domain.rs:376` ("A domain form not built yet"), `domain.rs:60` (an unmet owed bound or an `Error|Var|Param` domain type → "a form not built yet too"), `domain.rs:86, 272, 280` (domains or types set aside get `Ty::Error`).
- `expr.rs` `unbuilt_expr` and the 52 heuristic-unbuilt sites in the appendix. These emit an `Unbuilt` diagnostic and return `error_node`, so to every consumer an unbuilt node is the same `Ty::Error` as a broken one (fact). The design's separate code exists only in the diagnostic, not in the type.
- `crates/cpl-items/src/decls/tyconv.rs`: `unbuilt(...)` for `mut ?T`, value ranges, inferred values, alphabet literals and literal types, then `Ty::Error`.

### 1d. Unsolved: an open variable becomes Error (zonk, finish and default paths)
| site | mechanism | class |
|---|---|---|
| `unify.rs:226` (`zonk`) | `Ty::Var(_) => Ty::Error`. Every variable still open at zonk becomes Error, with no diagnostic of its own | **unsolved** |
| `unify.rs:213` (`zonk` of a const) | a const argument that cannot be evaluated → `Ty::Error` | unsolved/ambiguous |
| `oblige.rs:~88` (solve loop) | obligations are zonked each round, so an open argument reads as Error ("An unknown is the error, as zonked"). d2935c7d5's comment documents this | unsolved read as broken |
| `unify.rs:450-452` (`unify_now`) | `Var ~ Error` binds the variable to `Ty::Error`, which spreads the poison into everything that shares the variable | broken→spreads |
| `oblige.rs:401-411` (`poison`) | after a failed bound, the open variables in its arguments are set to `Ty::Error` | broken→spreads |
| `oblige.rs:52-72` (`default_int`, R08.2.11) | final solve: entries still open default to `Int`. Fed by omitted defaults (`call.rs:1251`) and, since 00c667826, unwritten lambda params (`lambda.rs:196-203`). Any var **not** on this list falls to `unify.rs:226` | defaulting |
| `zonk.rs:58, 83` → `self.b.unsolved` | records only generic targs that remain vars and appear only in the result. `call.rs:146-167` (`unfixed_targs`) turns them into E0806 "nothing here says what `T` is" | unsolved, diagnosed |
| `lib.rs:387` (`top_global`) | a top-level local starts as `Ty::Error`, meaning "not known yet" | unsolved placeholder |
| `nested.rs:21, 99-100`, `stmt.rs:413` | binder/temp placeholders start as `Ty::Error` until the body fills them | unsolved placeholder |

### 1e. Error used as a wildcard or sentinel (does not mean failure)
- `unify.rs:51` (`open_holes`): `Ty::Error => self.new_ty()`. cpl-items encodes a written `_` hole as `Ty::Error` (`cpl-items/src/decls/tyconv.rs`), and this turns it back into a fresh var.
- `oblige.rs:269` `vec![Ty::Error; generics]` = "impl head params not yet set". `oblige.rs:630` likewise.
- `oblige.rs:330-331` `Fn(vec![Error; arity]) -> Error` = "any fn type of that arity" probe.
- `oblige.rs:582` (`take_impl`): an `Error` impl argument → `new_ty()`. This was f0e86fb65's bug site (§3).
- cpl-items `impls.rs`: missing impl args default to `Ty::Error`, and `Var|Error` count as "fits" at `impls.rs:536, 1037, 1200, 1221, 1227`.

### 1f. Fallbacks: `unwrap_or(Ty::Error)` when a shape is missing (ambiguous; a diagnostic exists only if the caller emitted one)
`assign.rs:215, 320`, `cell.rs:316, 674`, `domain.rs:412, 432`, `expr.rs:437, 989`, `index.rs:562`, `lambda.rs:301, 361`, `loops.rs:76, 241`, `memo.rs:62`, `pattern.rs:813, 985`, `question.rs:74`, `range.rs:275`, `synth.rs:242`, `unify.rs:566, 832`, `variants.rs:37`.

### 1g. Guards that report Error without a diagnostic (E9999)
| guard | condition | silenced by |
|---|---|---|
| `decided.rs:90-117` `unexplained_errors` → `Msg::unexplained` (code INTERNAL = E9999, `cpl-base/src/msg.rs:136-138`) | the first non-synthetic, non-temp local whose type `mentions_error` | **any** diagnostic since the body's checkpoint `errs` (`decided.rs:91`), counted, not matched to a cause |
| `decided.rs:119-131` `unexplained_top` (called `lib.rs:1439`) | top-level lets that ran, plus all inner locals (inner locals added in d2935c7d5) | same |
| `lib.rs:1879` | per fn body | same |
| `lib.rs:1410-1412` "global never filled" → `Msg::internal` | `!filled && ty == Ty::Error` | `cx.errors.is_empty()` |
| `crates/cpl-driver/src/lib.rs:899-901` | drops every `unexplained` diagnostic when **any** other diagnostic is in the run | - |

**Inference:** the guard can see only the Error state that survives to the end. Its diagnostic is located at the local's `let`, or at offset 0 when the local has none (`decided.rs:113`), not at the cause. Because the driver drops E9999 whenever another diagnostic exists, a damaged file almost never shows E9999 (see §4: 0 E9999 in about 3,200 mutants). The guard is effectively active only on otherwise-clean programs.

## 2. Consumers that branch on Error or on an open variable

### 2a. Treat `Var` and `Error` the same (unsolved and broken not told apart)
| site | effect |
|---|---|
| `unify.rs:633` `fits` | `Var|Error` fits anything |
| `unify.rs:1512` | "has no variable or error left": the same test for both |
| `unify.rs:1098` | no `T → ?T` coercion when `have` is `Var|Error` |
| `members.rs:32` | skips the member list when the receiver is `Error|Var` |
| `members.rs:221, 235` | `TypeFit::Open` for `None|Var|Error` (editor completion) |
| `member.rs:171` | `has_impl` excludes `Var|Error` |
| `member.rs:472` | `Error|Param|Var`: no static member lookup |
| `pattern.rs:285` | "type not known" = `Error|Var`: the pattern only binds names |
| `range.rs:561` | `int_like || Error|Var|Param` |
| `stmt.rs:480` | a condition accepts `Bool|Var|Error` |
| `domain.rs:60` | `Error|Var|Param` (or `erred_since`) → silent / unbuilt |
| `variants.rs:441` | `known = !Error|Var`: no exhaustiveness count |
| `oblige.rs:254` (last solve) | a leftover bound on `Var|Error` or `mentions_error` → `continue`, silently. Only `n>1` candidates on a concrete type is reported (ambiguous) |
| cpl-items `impls.rs:536, 1037, 1200, 1221, 1227`, `views.rs:453`, `decls/members.rs:31` | `Var|Error` match any impl head |

### 2b. Branch on Error only (silencing or poisoning)
- `member.rs:56, 1189`: an Error receiver → error node, silent.
- `oblige.rs:150`: `Some(false) if mentions_error(t)` → `poison`, silent.
- `oblige.rs:526, 535`: a row bound on `Error` is met (`Some(true)`).
- `oblige.rs:559` (f0e86fb65): an Error-holding type fixes head params to Error.
- `lib.rs:1615`: a fall-through return check is silent on an `Error` return type.
- `question.rs:62, 102`, `variants.rs:307`, `pattern.rs:205, 330`, `cell.rs:294`, `range.rs:793`: silent on Error.
- `index.rs` (after bc65b7cf7): `mentions_error` short-circuits only when no read exists.
- `resolved.rs:340-343, 392`: editor probes treat a `TK::Error` result as "not a member".

### 2c. Branch on open variables only
- `oblige.rs:396-420`: `unknown` (holds a `Var`) versus `mentions_error` (holds an `Error`). These are the only two predicates that keep the states apart, and `poison` (`:401-411`) immediately converts the first into the second.
- `zonk.rs:58, 83`: result-only open targs → E0806. An open var anywhere else gets no diagnostic of its own and becomes Error at `unify.rs:226`.
- `oblige.rs:52-72`: `default_int` (Int defaulting).

### 2d. Silencing by count, not by cause
`call.rs:148` (E0806 skipped if any error since `errs`), `decided.rs:91` (E9999 skipped likewise), `lib.rs:1410`, `domain.rs:60` (`erred_since(mark)`), driver `lib.rs:899`. **Inference:** an unrelated earlier error in the same body hides a real unsolved var or an unexplained Error, and a real unsolved var that was never diagnosed shows up as E9999 on an otherwise clean program. Both outcomes come from not knowing which diagnostic an Error belongs to.

## 3. The four bugs: mechanism

| commit | subject | mechanism |
|---|---|---|
| f0e86fb65 | check: meet a bound on a type holding the error at the error | **Error → fresh Var.** `take_impl` mapped every `Ty::Error` impl argument to `new_ty()` (`oblige.rs:582`). A bound on `List<<error>>: Bidir<_>` therefore became `List<?>: Bidir<?>`, an unsolved var, and the method choice turned ambiguous next to the original E0201. Fix (`oblige.rs:559`, +4): when `mentions_error(open)`, the head params are fixed to the Error-holding type, so the bound is met at the error. Broken was turned into unsolved. |
| d2935c7d5 | check: keep an open bound open while it waits for an impl head | **Unsolved → Error by zonk.** A partially open bound with no matching impl head yet was requeued in its zonked form (`oblige.rs:97-102, 237`). Zonk turned its open parts into `Ty::Error` (`unify.rs:226`), and the next pass met an Error-shaped bound, which is silently "met" or poisoned (`oblige.rs:150`), leaving a local `<error>` that no diagnostic explains. Fix: requeue the original open type and count it as waiting. The same commit widened the E9999 guard to inner locals (`decided.rs:116-127`). Unsolved was turned into broken. |
| 00c667826 | check: default an unwritten lambda parameter nothing fixes to int | **Unsolved, not defaulted, then zonked to Error.** An unwritten lambda param reached only through a fn type (`E -> …`) was not pushed to `default_int`. Its var stayed open, `zonk` made it Error, and E9999 fired. Fix: `lambda.rs:196-203` pushes it to `default_int` (R08.2.11); `call.rs:1251` and `lib.rs:747` adjusted. It also dropped an `Unbuilt` import (`lambda.rs:7`): the lambda form had been treated as unbuilt. Unsolved was reported as an internal bug. |
| bc65b7cf7 | check: read an error list's cell instead of skipping the read | **Error poisons too early and skips real work.** An indexed read whose list type held an Error returned an error node at once (`index.rs:15-18`, removed). The read, member and `mut self` lookup never ran, so a later op was left as `TK::Error`, lowering emitted the runtime `Untyped` check, and the Dijkstra case trapped with R0403. Fix: look the read up first and propagate Error only when no read exists (`index.rs:24`). `recv_fixes_error` (`members.rs:298-304`, `member.rs:112`) unifies an Error-holding receiver with the member's `self_ty`. Partly-broken was treated as wholly broken. |

**Inference, the common thread:** all four come from the code moving between Var and Error without knowing which it holds. f0e86fb65 went Error→Var, d2935c7d5 and 00c667826 went Var→Error, and bc65b7cf7 read "mentions Error" as "nothing to do". The E9999 guard caught 2 of the 4.

## 4. Recovery mutants

Commands. Binary copied from `target/debug/build/cpl-cases-bin/<hash>/out/recovery_mutants-<hash>`, run from `crates/cpl-cases-bin` with `timeout 175`:
- **Gate sample** (`--test-threads 4`): **4 passed, 0 failed (31 s)**.
- **`CPL_RECOVER_ALL=1`**, 4 shards in parallel: each was killed at the 175 s cap (exit 124), so this is a **partial run: 36 of the 200 files, about 3,240 mutants, 287 findings**. The full run needs CI or `cargo xtask full`.

| failure class | count (partial) | minimal repro |
|---|---|---|
| spurious diagnostic far from the damage (`recover.cause-local`) | 275. By code: E0301 62, E0302 56, E0204 28, E0701 23, E0201 21, E0305 16, E0501 14, E0603 12, E0806 11, E0606 10, E0203 9, E0107 3 | `corpus/problems/egoi22p7/port.cp` with line 21 `let wires: … = read()` changed to `==`. `cpl check` gives E0103 at 21:32 (right), then **E0403 at 32:5** (``wired` holds a lent value``) and **E0501 at 89:1**. *Inference:* the failed `let` leaves `wires`/`designs` Error-typed, and ownership runs on a body with a type error (recovery.md R-rule says it should not). Second shape, from the run: `E0301 … a Tuple3<<error>, <error>, <error>> indexes a [Tuple3<Row, <error>, Zeros>] array`. **`<error>` is printed inside a diagnostic**, which means a type mentioning Error did not silence the index check. |
| panic `cpl-items/src/decls/imports.rs:39:70` "range end index 2 out of range for slice of length 1" | 7 | damage "cut mid-use": a file ending in `use std.marks.{Arena, Id}` / `use std.` (kept mutant 194). `s.path[..k]` with `k` taken from `u.path()`, which is longer than `UseForm::read`'s `path`. Reached on the workspace/editor path. `cpl check` on the same two lines does not panic, but gives 3 diagnostics for one cut, one zero-width at 1:1 (`E0501: `` has no pub `std` the slice declares`), which recovery.md calls a bug. |
| panic `cpl-check/src/resolved.rs:518:9` `debug_assert` "a token resolved twice" | 5 | `corpus/problems/noi23p1/port.cp:30` `var hori = [H] _ => …` with `]` deleted. Same for `:53` `events.push` → `events.,push`, `cf2237i1:46` `Edge.One` → `Edge.=One`, `egoi22p7:69` `..=` → `.=`. Two `Resolved` records for one token, with different `Error { wanted: Member(…) }` payloads: the editor probe re-checks an error node and records it twice. |
| E9999 | **0** | none. *Inference:* masked by `cpl-driver/src/lib.rs:899-901`, which drops E9999 whenever another diagnostic exists, which is always true for damaged text. The harness checks `codes::INTERNAL` (`recovery_mutants.rs:286`) after that filter. |
| twice-differs / fresh-differs / bad spans / fix adds a syntax error | 0 in the partial run | - |
| missing facts | **not measured** | `recovery_mutants.rs` has no hover, fact or resolution-completeness assertion (grep for `fact|hover|resolution` finds nothing). This class has no data. |

## 5. `tests/status.tsv`: check rows that are wrong-error or wrong-reject

**327 rows** (85 wrong-error, 242 wrong-reject). Grouped by message shape with backticked names and numbers normalised. *Inference:* the cause is read only from the message text.

| # | n | cause (from message) | sample case |
|---|---|---|---|
| 1 | 50 | reject: E0606 `T` does not implement `Trait` (a missing operator/trait impl, e.g. `List * Int`) | `core-01/list-repeat-times-n.cp` (`List<Int>` does not implement `Mul`) |
| 2 | 46 | reject: E0302 expected/found mismatch (domain/range types, `0..=n-1` vs `0..n`) | `core-02/large-local-array.cp` (`Array<0..=3999999,Int>` vs `Array<0..4000000,Int>`) |
| 3 | 42 | reject: E0203 `T` has no member `m` | `core-01/left-to-right.cp` (`Log` has no member `v`) |
| 4 | 12 | wrong-error: E0606 does-not-implement where another code was wanted | `core-02/str-plus-int.cp` (wanted E0309) |
| 5 | 9 | wrong-error: E0302 mismatch where another code was wanted | `core-01/rb1-q34-chain-with-eq.cp` (wanted E0111) |
| 6 | 9 | wrong-error: E0203 no member (wrong line or wrong code) | `core-02/a-2d-shape-without-new-rejected.cp` |
| 7 | 9 | reject: E0301 an `Int` indexes a view keyed by `K` | `core-04/grid-rows-cols-views.cp` |
| 8 | 8 | reject: E0201 no `x` in scope (std name missing) | `core-01/argmax-names-the-position.cp` |
| 9 | 7 | reject: E0310 no `fn f` takes named args | `core-06/variadic-named-args-make-record.cp` |
| 10 | 5 | reject: E0203 `T` has no `m` (e.g. `()` has no `iter`) | `core-07/runs-linked-keep-keys.cp` |
| 11 | 5 | reject: E0303 expected N arguments | `std-models/math-sums.cp` |
| 12 | 4 | reject: E0806 nothing here says what `T` is (unsolved targ) | `core-02/optional-walks-through-present.cp` |
| 13 | 4 | reject: E0203 `m` is a method: call it with `()` | `core-04/library-domain-sized-in-the-branch-taken.cp` |
| 14 | 4 | reject: E0606 `A.m` needs a bound on `A` (R08.2.2) | `core-04/type-param-enum-has-domain-members.cp` |
| 15 | 4 | reject: E0305 `T` is not indexed: no `Indexed` impl | `core-05/place-under-a-user-at-beside-a-node-get.cp` |

The remaining 109 rows fall into 76 smaller shapes, each ≤4: wrong-error E0305/E0310/E0204, syntax-stage codes on check rows, own-stage E0603/E0602/E0608, and E0806 "type of `v` not known".
*Inference:* only row 12 (and the 2-row "type of `v` is not known here") is directly the unsolved-var path of §1d. The large groups are missing impls or members and domain/range typing, not Error conflation.

## Appendix: every Error-producing site in `crates/cpl-check/src` (heuristic class, see §1)
```
assign.rs:215	fallback(default)	let ty = cx.cell_of(&c.ty).unwrap_or(Ty::Error);
assign.rs:320	inherited/ambiguous	_ => Ty::Error,
call.rs:115	inherited/ambiguous	ArgValue::Missing => Self::error_node(a.at),
call.rs:140	broken(diag nearby)	return Self::error_node(span);
call.rs:240	broken(diag nearby)	Some(Self::error_node(span))
call.rs:283	inherited/ambiguous	None => return Self::error_node(span),
call.rs:335	broken(diag nearby)	Ty::Error => return mk(TK::Error, Ty::Error),
call.rs:396	inherited/ambiguous	return Self::error_node(span);
call.rs:472	unbuilt	mk(TK::Error, Ty::Error)
call.rs:482	broken(diag nearby)	mk(TK::Error, Ty::Error)
call.rs:564	broken(diag nearby)	return Self::error_node(span);
call.rs:628	unbuilt	return Self::error_node(span);
call.rs:709	broken(diag nearby)	kind: TK::Error,
call.rs:710	broken(diag nearby)	ty: Ty::Error,
call.rs:720	inherited/ambiguous	kind: TK::Error,
call.rs:721	inherited/ambiguous	ty: Ty::Error,
call.rs:734	broken(diag nearby)	kind: TK::Error,
call.rs:735	broken(diag nearby)	ty: Ty::Error,
call.rs:781	broken(diag nearby)	return Self::error_node(span);
call.rs:929	unbuilt	return Self::error_node(at);
call.rs:1122	inherited/ambiguous	None => Some(TArg::Value(Self::error_node(at))),
call.rs:1255	inherited/ambiguous	kind: TK::Error,
call.rs:1256	inherited/ambiguous	ty: Ty::Error,
call.rs:1395	inherited/ambiguous	ArgValue::Missing => return TArg::Value(Self::error_node(a.at)),
call.rs:1404	inherited/ambiguous	return TArg::Value(Self::error_node(at));
call.rs:1435	unbuilt	return TArg::Mut(Self::error_node(at));
cell.rs:294	inherited/ambiguous	if !matches!(rt, Ty::Error) {
cell.rs:473	broken(diag nearby)	return Self::error_node(span);
cell.rs:476	broken(diag nearby)	return Self::error_node(span);
cell.rs:674	fallback(default)	let ty = self.optional_of(&c.ty).unwrap_or(Ty::Error);
domain.rs:60	broken(diag nearby)	if self.erred_since(mark) || unmet || matches!(t, Ty::Error | Ty::Var(
domain.rs:86	broken(diag nearby)	self.b.doms.insert(sym, Ty::Error);
domain.rs:272	broken(diag nearby)	self.b.types.insert(sym, Ty::Error);
domain.rs:280	broken(diag nearby)	self.b.types.insert(sym, Ty::Error);
domain.rs:376	unbuilt	self.b.doms.insert(sym, Ty::Error);
domain.rs:412	fallback(default)	let first = read(0, fields.first().cloned().unwrap_or(Ty::Error));
domain.rs:432	unbuilt	let ty = fields.get(k).cloned().unwrap_or(Ty::Error);
domain.rs:539	broken(diag nearby)	kind: TK::Error,
domain.rs:540	broken(diag nearby)	ty: Ty::Error,
expr.rs:26	broken(diag nearby)	return Self::error_node(span);
expr.rs:62	broken(diag nearby)	return Self::error_node(span);
expr.rs:97	unbuilt	kind: TK::Error,
expr.rs:98	unbuilt	ty: Ty::Error,
expr.rs:167	inherited/ambiguous	return Self::error_node(span);
expr.rs:171	unbuilt	return Self::error_node(span);
expr.rs:179	unbuilt	return Self::error_node(span);
expr.rs:189	unbuilt	return Self::error_node(span);
expr.rs:249	broken(diag nearby)	kind: TK::Error,
expr.rs:250	broken(diag nearby)	ty: Ty::Error,
expr.rs:302	broken(diag nearby)	kind: TK::Error,
expr.rs:303	broken(diag nearby)	ty: Ty::Error,
expr.rs:373	inherited/ambiguous	CmpOp::In | CmpOp::NotIn => return mk(TK::Error, Ty::Error),
expr.rs:382	broken(diag nearby)	return mk(TK::Error, Ty::Error);
expr.rs:490	broken(diag nearby)	return mk(TK::Error, Ty::Error);
expr.rs:531	fallback(default)	.unwrap_or_else(|| Self::error_node(span)),
expr.rs:533	inherited/ambiguous	None => Self::error_node(span),
expr.rs:537	inherited/ambiguous	None => Self::error_node(span),
expr.rs:548	inherited/ambiguous	None => Self::error_node(span),
expr.rs:565	inherited/ambiguous	None => Self::error_node(span),
expr.rs:577	inherited/ambiguous	None => Self::error_node(span),
expr.rs:582	inherited/ambiguous	_ => Self::error_node(span),
expr.rs:586	inherited/ambiguous	_ => Self::error_node(span),
expr.rs:642	unbuilt	Self::error_node(span)
expr.rs:647	unbuilt	return Self::error_node(span);
expr.rs:693	inherited/ambiguous	return Self::error_node(span);
expr.rs:708	inherited/ambiguous	return Self::error_node(span);
expr.rs:723	inherited/ambiguous	return Self::error_node(span);
expr.rs:786	inherited/ambiguous	return Self::error_node(span);
expr.rs:803	broken(diag nearby)	return Self::error_node(span);
expr.rs:810	broken(diag nearby)	return Self::error_node(span);
expr.rs:813	inherited/ambiguous	return Self::error_node(span);
expr.rs:837	inherited/ambiguous	return Self::error_node(span);
expr.rs:846	broken(diag nearby)	return Self::error_node(span);
expr.rs:879	inherited/ambiguous	return Self::error_node(span);
expr.rs:925	inherited/ambiguous	Ok(None) => Self::error_node(span),
expr.rs:934	inherited/ambiguous	return Self::error_node(span);
expr.rs:960	inherited/ambiguous	return Self::error_node(span);
expr.rs:989	fallback(default)	let dty = self.domain_of_name(&callee).unwrap_or(Ty::Error);
expr.rs:992	inherited/ambiguous	None => Self::error_node(span),
expr.rs:1011	inherited/ambiguous	return Self::error_node(span);
expr.rs:1020	inherited/ambiguous	return Self::error_node(span);
expr.rs:1050	inherited/ambiguous	return Self::error_node(span);
expr.rs:1061	fallback(default)	let t = want.cloned().unwrap_or(Ty::Error);
expr.rs:1064	inherited/ambiguous	None => Self::error_node(span),
expr.rs:1079	broken(diag nearby)	Self::error_node(span)
expr.rs:1228	inherited/ambiguous	return Self::error_node(span);
expr.rs:1234	inherited/ambiguous	None => Self::error_node(span),
expr.rs:1248	unbuilt	mk(TK::Error, Ty::Error)
expr.rs:1262	unbuilt	Self::error_node(span)
expr.rs:1264	unbuilt	None => Self::error_node(span),
expr.rs:1266	unbuilt	_ => Self::error_node(span),
expr.rs:1286	unbuilt	return Self::error_node(span);
expr.rs:1311	unbuilt	None => Self::error_node(span),
expr.rs:1375	inherited/ambiguous	None if want.is_some_and(|w| self.shallow(w) == Ty::Error) => {
expr.rs:1376	inherited/ambiguous	return mk(TK::Error, Ty::Error);
expr.rs:1383	fallback(default)	let w = want.cloned().unwrap_or(Ty::Error);
expr.rs:1395	broken(diag nearby)	return mk(TK::Error, Ty::Error);
expr.rs:1399	broken(diag nearby)	let inner = self.optional_of(&ty).unwrap_or(Ty::Error);
expr.rs:1407	inherited/ambiguous	return Self::error_node(span);
expr.rs:1445	unbuilt	return mk(TK::Error, Ty::Error);
expr.rs:1461	broken(diag nearby)	return Self::error_node(span);
expr.rs:1466	broken(diag nearby)	BinOp::Spaceship => Self::error_node(span),
expr.rs:1514	unbuilt	return mk(TK::Error, Ty::Error);
expr.rs:1560	inherited/ambiguous	return Self::error_node(span);
expr.rs:1581	inherited/ambiguous	return Self::error_node(span);
expr.rs:1612	broken(diag nearby)	return Self::error_node(span);
expr.rs:1631	inherited/ambiguous	return Self::error_node(span);
expr.rs:1689	unbuilt	return Self::error_node(span);
expr.rs:1724	inherited/ambiguous	return Self::error_node(span);
expr.rs:1759	broken(diag nearby)	Self::error_node(span)
expr.rs:1764	unbuilt	Self::error_node(span)
fields.rs:106	unbuilt	return Self::error_node(span);
getter.rs:22	inherited/ambiguous	let called = matches!(self.shallow(&v.ty), Ty::Fn(..) | Ty::Clo(_) | T
getter.rs:25	inherited/ambiguous	return Self::error_node(span);
has_bound.rs:10	unbuilt	kind: TK::Error,
has_bound.rs:11	unbuilt	ty: Ty::Error,
ifs.rs:103	inherited/ambiguous	true => Self::error_node(c.span),
ifs.rs:126	unbuilt	return Self::error_node(span);
ifs.rs:155	unbuilt	return Self::error_node(span);
index.rs:24	inherited/ambiguous	_ if self.mentions_error(&rt) => return Self::error_node(span),
index.rs:35	broken(diag nearby)	kind: TK::Error,
index.rs:36	broken(diag nearby)	ty: Ty::Error,
index.rs:125	broken(diag nearby)	kind: TK::Error,
index.rs:126	broken(diag nearby)	ty: Ty::Error,
index.rs:521	unbuilt	kind: TK::Error,
index.rs:522	unbuilt	ty: Ty::Error,
index.rs:562	fallback(default)	let inner = self.optional_of(&pty).unwrap_or(Ty::Error);
lambda.rs:261	broken(diag nearby)	return mk(TK::Error, Ty::Error);
lambda.rs:361	fallback(default)	let ty = tys.get(k).cloned().unwrap_or(Ty::Error);
laws.rs:25	inherited/ambiguous	return Self::error_node(span);
laws.rs:31	broken(diag nearby)	return Self::error_node(span);
laws.rs:39	broken(diag nearby)	return Self::error_node(span);
laws.rs:162	inherited/ambiguous	return Self::error_node(span);
lib.rs:387	inherited/ambiguous	ty: Ty::Error,
lib.rs:1412	broken(diag nearby)	let unfilled = !filled && cx.globals[g].ty == Ty::Error;
lib.rs:1494	broken(diag nearby)	kind: TK::Error,
lib.rs:1495	broken(diag nearby)	ty: Ty::Error,
lib.rs:1615	broken(diag nearby)	if matches!(self.shallow(ret), Ty::Unit | Ty::Error) {
lib.rs:1763	broken(diag nearby)	_ if refused => Self::error_node(Span::new(0, 0)),
lib.rs:1788	unbuilt	kind: TK::Error,
lib.rs:1789	unbuilt	ty: Ty::Error,
lib.rs:1853	unbuilt	kind: TK::Error,
lib.rs:1854	unbuilt	ty: Ty::Error,
list.rs:333	inherited/ambiguous	kind: TK::Error,
list.rs:334	inherited/ambiguous	ty: Ty::Error,
list.rs:371	broken(diag nearby)	return Self::error_node(span);
loops.rs:76	broken(diag nearby)	elem = Ty::Error;
loops.rs:241	broken(diag nearby)	let ty = tys.get(k).cloned().unwrap_or(Ty::Error);
member.rs:57	inherited/ambiguous	return Self::error_node(span);
member.rs:66	broken(diag nearby)	return Self::error_node(span);
member.rs:77	broken(diag nearby)	kind: TK::Error,
member.rs:78	broken(diag nearby)	ty: Ty::Error,
member.rs:171	inherited/ambiguous	t => !matches!(t, Ty::Var(_) | Ty::Error) && self.impls().has_impl(t, 
member.rs:340	broken(diag nearby)	Self::error_node(span)
member.rs:377	broken(diag nearby)	return Some(Self::error_node(span));
member.rs:429	broken(diag nearby)	Self::error_node(span)
member.rs:472	inherited/ambiguous	if matches!(t, Ty::Error | Ty::Param(_) | Ty::Var(_)) {
member.rs:486	inherited/ambiguous	return Some(Self::error_node(span));
member.rs:540	broken(diag nearby)	return Some(Self::error_node(span));
member.rs:591	broken(diag nearby)	return Some(Self::error_node(span));
member.rs:756	broken(diag nearby)	kind: TK::Error,
member.rs:757	broken(diag nearby)	ty: Ty::Error,
member.rs:799	inherited/ambiguous	kind: TK::Error,
member.rs:800	inherited/ambiguous	ty: Ty::Error,
member.rs:1048	broken(diag nearby)	kind: TK::Error,
member.rs:1049	broken(diag nearby)	ty: Ty::Error,
member.rs:1073	inherited/ambiguous	return Self::error_node(span);
member.rs:1108	inherited/ambiguous	return Self::error_node(span);
member.rs:1190	inherited/ambiguous	return Self::error_node(span);
member.rs:1269	broken(diag nearby)	return Self::error_node(span);
member.rs:1290	inherited/ambiguous	kind: TK::Error,
member.rs:1291	inherited/ambiguous	ty: Ty::Error,
member.rs:1310	inherited/ambiguous	None => return Self::error_node(span),
member.rs:1355	broken(diag nearby)	return Self::error_node(span);
members.rs:32	inherited/ambiguous	if matches!(rt, Ty::Error | Ty::Var(_)) {
members.rs:221	inherited/ambiguous	.filter(|w| !matches!(w, Ty::Var(_) | Ty::Error));
members.rs:235	inherited/ambiguous	None | Some(Ty::Var(_) | Ty::Error) => TypeFit::Open,
members.rs:343	broken(diag nearby)	Self::error_node(span)
memo.rs:62	inherited/ambiguous	None => Ty::Error,
missing.rs:36	broken(diag nearby)	kind: TK::Error,
missing.rs:37	broken(diag nearby)	ty: Ty::Error,
missing.rs:42	broken(diag nearby)	return Self::error_node(span);
missing.rs:59	broken(diag nearby)	return Self::error_node(span);
missing.rs:72	broken(diag nearby)	kind: TK::Error,
missing.rs:73	broken(diag nearby)	ty: Ty::Error,
nested.rs:21	inherited/ambiguous	(None, None) => Ty::Error,
nested.rs:99	unbuilt	Some(n) => self.bind(n, Ty::Error),
nested.rs:100	unbuilt	None => self.temp("$body", Ty::Error),
oblige.rs:269	inherited/ambiguous	let targs = vec![Ty::Error; self.impls().imp(k).generics.len()];
oblige.rs:330	broken(diag nearby)	vec![Ty::Error; arity],
oblige.rs:331	inherited/ambiguous	Box::new(Ty::Error),
oblige.rs:397	inherited/ambiguous	self.holds(t, &|t| *t == Ty::Error)
oblige.rs:410	inherited/ambiguous	self.b.tys[x] = Some(Ty::Error);
oblige.rs:526	inherited/ambiguous	if self.items.t(r.tr).row && !matches!(t, Ty::Error) && self.fitting(t
oblige.rs:630	inherited/ambiguous	let open = vec![Ty::Error; im.generics.len()];
pattern.rs:154	inherited/ambiguous	let l = self.bind_as(n.text(), Ty::Error, mutable, span);
pattern.rs:157	inherited/ambiguous	kind: TK::Error,
pattern.rs:158	inherited/ambiguous	ty: Ty::Error,
pattern.rs:285	unbuilt	matches!(t, Ty::Error | Ty::Var(_))
pattern.rs:813	fallback(default)	let at = |k: usize| tys.get(k).cloned().unwrap_or(Ty::Error);
pattern.rs:985	fallback(default)	.map_or_else(|| vec![Ty::Error; ps.len()], |c| c.1.clone());
question.rs:46	broken(diag nearby)	kind: TK::Error,
question.rs:47	broken(diag nearby)	ty: Ty::Error,
question.rs:74	fallback(default)	let inner = self.optional_of(&opt).unwrap_or(Ty::Error);
question.rs:98	unbuilt	return Self::error_node(span);
question.rs:107	unbuilt	return Self::error_node(span);
question.rs:194	inherited/ambiguous	return Self::error_node(span);
question.rs:205	unbuilt	return mk(TK::Error, Ty::Error);
range.rs:275	inherited/ambiguous	_ => Ty::Error,
range.rs:305	unbuilt	Self::error_node(span)
range.rs:492	broken(diag nearby)	return Self::error_node(span);
range.rs:561	inherited/ambiguous	if int_like || matches!(t, Ty::Error | Ty::Var(_) | Ty::Param(_)) {
range.rs:611	broken(diag nearby)	return Self::error_node(span);
range.rs:619	broken(diag nearby)	return Self::error_node(span);
range.rs:637	broken(diag nearby)	return Err(Box::new(Self::error_node(span)));
range.rs:641	broken(diag nearby)	return Err(Box::new(Self::error_node(span)));
range.rs:676	unbuilt	return Err(Box::new(Self::error_node(span)));
range.rs:692	fallback(default)	(self.cut_piece(l, h, inclusive, d, span)).unwrap_or(Self::error_node(
range.rs:709	broken(diag nearby)	return Err(Box::new(Self::error_node(span)));
range.rs:793	inherited/ambiguous	if !matches!(self.shallow(&v.ty), Ty::Int | Ty::Range(..) | Ty::Error)
range.rs:804	unbuilt	return Self::error_node(v.span);
range.rs:1067	broken(diag nearby)	Ok(Self::error_node(span))
recipe.rs:41	inherited/ambiguous	kind: TK::Error,
recipe.rs:42	inherited/ambiguous	ty: Ty::Error,
resolved.rs:340	inherited/ambiguous	of_type.is_none() || self.probe(|c| !matches!(c.expr(&base, None).ty, 
resolved.rs:343	inherited/ambiguous	false => Ty::Error,
resolved.rs:353	inherited/ambiguous	Self::error_node(span)
resolved.rs:379	broken(diag nearby)	self.let_pattern(&k, false, Self::error_node(span), &mut Vec::new());
resolved.rs:416	inherited/ambiguous	Self::error_node(at)
stmt.rs:241	inherited/ambiguous	return Self::error_node(span);
stmt.rs:413	broken(diag nearby)	self.bind(n, Ty::Error);
stmt.rs:476	inherited/ambiguous	return Self::error_node(self.at(e));
stmt.rs:480	inherited/ambiguous	if matches!(t, Ty::Bool | Ty::Var(_) | Ty::Error) || self.coercion(&t,
stmt.rs:491	broken(diag nearby)	kind: TK::Error,
stmt.rs:516	inherited/ambiguous	Test::Broken => return mk(TK::Error, span),
stmt.rs:561	unbuilt	kind: TK::Error,
stmt.rs:562	unbuilt	ty: Ty::Error,
stmt.rs:915	inherited/ambiguous	let v = Self::error_node(at);
stmt.rs:1115	unbuilt	self.bind_named(&name, Ty::Error);
synth.rs:135	fallback(default)	.unwrap_or_else(|| Self::error_node(span))
synth.rs:181	inherited/ambiguous	return Self::error_node(span);
synth.rs:213	inherited/ambiguous	return Self::error_node(span);
synth.rs:232	fallback(default)	.unwrap_or_else(|| Self::error_node(span))
synth.rs:242	fallback(default)	.unwrap_or(Ty::Error);
synth.rs:246	inherited/ambiguous	_ => Self::error_node(span),
synth.rs:316	broken(diag nearby)	return Self::error_node(span);
synth.rs:320	inherited/ambiguous	None => Self::error_node(span),
synth.rs:327	inherited/ambiguous	return Self::error_node(span);
synth.rs:343	inherited/ambiguous	return vec![Self::error_node(span)];
synth.rs:355	broken(diag nearby)	out.push(Self::error_node(span));
synth.rs:371	inherited/ambiguous	return Self::error_node(span);
synth.rs:376	broken(diag nearby)	return Self::error_node(span);
synth.rs:389	broken(diag nearby)	return Self::error_node(span);
synth.rs:417	fallback(default)	(self.type_static(t.clone(), at, None, span)).unwrap_or_else(|| Self::
synth.rs:423	inherited/ambiguous	return Self::error_node(span);
synth.rs:458	inherited/ambiguous	return Self::error_node(span);
synth.rs:506	inherited/ambiguous	return Self::error_node(span);
synth.rs:509	inherited/ambiguous	return Self::error_node(span);
targs.rs:13	unbuilt	kind: TK::Error,
targs.rs:14	unbuilt	ty: Ty::Error,
targs.rs:87	unbuilt	kind: TK::Error,
targs.rs:88	unbuilt	ty: Ty::Error,
top.rs:15	inherited/ambiguous	None => Self::error_node(span),
unify.rs:213	inherited/ambiguous	None => Ty::Error,
unify.rs:226	inherited/ambiguous	Ty::Var(_) => Ty::Error,
unify.rs:450	inherited/ambiguous	(Ty::Var(x), Ty::Error) | (Ty::Error, Ty::Var(x)) => {
unify.rs:452	inherited/ambiguous	self.b.tys[*x] = Some(Ty::Error);
unify.rs:455	inherited/ambiguous	(Ty::Error, _) | (_, Ty::Error) => true,
unify.rs:566	inherited/ambiguous	None => Ty::Error,
unify.rs:633	inherited/ambiguous	(Ty::Var(_) | Ty::Error, _) | (_, Ty::Var(_) | Ty::Error) => true,
unify.rs:832	fallback(default)	let inner = self.optional_of(&v.ty).unwrap_or(Ty::Error);
unify.rs:922	inherited/ambiguous	None => Self::error_node(span),
unify.rs:935	broken(diag nearby)	return Self::error_node(span);
unify.rs:948	unbuilt	return Self::error_node(span);
unify.rs:1098	inherited/ambiguous	if self.optional_of(&have).is_none() && !matches!(have, Ty::Var(_) | T
variants.rs:37	fallback(default)	let to = decls::prim_type(n).unwrap_or(Ty::Error);
variants.rs:76	unbuilt	return mk(TK::Error, Ty::Error);
variants.rs:258	inherited/ambiguous	return Self::error_node(span);
variants.rs:302	inherited/ambiguous	kind: TK::Error,
variants.rs:303	inherited/ambiguous	ty: Ty::Error,
variants.rs:434	inherited/ambiguous	return Self::error_node(span);
variants.rs:441	inherited/ambiguous	let known = !matches!(xt, Ty::Error | Ty::Var(_));
variants.rs:518	broken(diag nearby)	mk(TK::Error, ty.clone())
variants.rs:525	broken(diag nearby)	let none = mk(TK::Error, ty.clone());
variants.rs:531	inherited/ambiguous	None => mk(TK::Error, ty.clone()),
```
