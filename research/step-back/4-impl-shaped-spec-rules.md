# 4. Spec rules written from the implementation

Status: findings plus a process proposal, 2026-11-30. Scope: `spec/`, `decisions.md`.

## The pattern

A rule is implementation-shaped when it says what callers see is decided by a function's
body, by the concrete types a call reaches, or by what a whole-program pass happens to find.
Those rules force a late stage (link, ownership) to reject code, so errors miss the editor and
point into code the user didn't write. Each one cost us real migration time.

## The five found so far

| Rule | Was | Now |
|---|---|---|
| Generic ownership (R05.2.2 hidden copies, R05.5.3) | An instance silently copies a `T` where it needs to | Decision 755: `T` is heap unless `T: Copy`; implementing (in progress) |
| `fields` walks (R08.2.13) | Body checked at each concrete type | Decision 756: field-wise bounds in the signature; to implement |
| Generic growth through a trait call (R08.2.10, E0319) | Found after monomorphization, in link | Open: a per-item rule in check, or keep as link's one exception (like Rust's recursion limit) |
| A struct return's `_` domain (R02.9.3, plus E0204's cycle rule R02.9.7) | Fixed by the body | Open: only the stated existential form `-> (domain P, ...)` |
| Duplicate `@role(trace)` fillers | Reported when a traced run showed a value | Fixed: reported where declared (ba663dd92) |

## Checked and fine

`grep` for instance-shaped wording in `spec/core`:
- R08.2.3 "everything is monomorphized": a lowering promise, not a typing rule.
- `if T: Bound` (08:294): chosen per instance, but both branches are checked generically.
- R08.4.3 row-polymorphic fns per record type: fine if the body is checked once (to verify).
- 13.4 structs monomorphized on lent vs owned field storage: representation only.
- 03:270 layout after monomorphization: representation only.

## Body-dependent but kept on purpose

- R10 (a call touches what its callee captures, at any depth). Keep, and surface it (doc 2).
- R7/R8 "a later use extends a lend", declaration order: inherent to non-lexical lends.

## A bigger gap: which errors a program reports

`facade-disagreements.tsv` compares the old pipeline (what tools use) with the new one on every
case: 1,310 cases disagree on diagnostics (1,948 rows "next wrong", 172 "old wrong", 99
undecided, 41 both wrong). Most are about which errors and how many: secondary errors after the
first, cascades. The spec pins the first error of a rejected program, but not the rest. Editor/CLI
parity and stable error tests need that pinned:
- Each rejecting case states its full error set, or the spec says "only the first error per item
  is normative; later ones are best effort" and tests compare only that.
- I'd pick the second: cheap, and it matches how contestants read errors.

## Process proposal

1. A principle in `handbook/language/`: "a caller's view of a fn is its signature".
2. A spec lint in `cargo xtask check`: rule text that says "each concrete", "per instance",
   "after monomorphization" or "the body decides" must cite a decision that justifies it.
3. Decide items 3 and 4 above after phase 1.
