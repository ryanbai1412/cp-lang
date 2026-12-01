# `lends` in fn types: soundness

Ryan approved fn types whose result borrows (2026-12-01): `Int -> lends List<Int>`. This note
works through how that interacts with the lend rules (R6 to R10) and closure model B (768, 769),
and fixes the rules the spec and checker take.

## The rule

A call through a fn value whose type says `-> lends R` returns a read lend. Its sources are what
the call read: the fn value's captures, and the call's read arguments. It is an ordinary lend
from then on: it freezes those sources for writing while it lives (R7), and it can't be returned
or stored past them (R8).

Without `lends`, a fn type promises an owned result, and a closure body returning a lend of a
capture or parameter is E0603 in the lambda, with the fix "write `.clone()`" (or, where the
closure goes into a written type, "say `-> lends`").

## Cases

1. **B's no-freeze closures.** The closure still doesn't freeze its captures; its *result* does.
   `let r = nb(0)` freezes `adj` while `r` lives, so `adj[0].push(9)` is E0602 there, and the
   stale-copy bug can't happen. Between such results, the owner writes `adj` freely.
2. **Calling again while a result lives.** Another `nb(1)` reads `adj` too: fine. A closure that
   writes `adj` conflicts with `r` at its call (R10 counts its captures).
3. **`move` closures.** A `move` closure owns its captures, so a result borrowing them borrows
   the closure value itself: the binding holding it can't move or drop while the result lives.
   `move` closures only read (E0609), so no call can change what a live result points at.
4. **Fn parameters.** Inside a callee, `by: T -> lends K` makes `by(x)` lent from the parameters
   `by` and `x`. As with any lent parameter, it may be held in locals and containers that die by
   return, and returned only through `lends(by, ..)`. This is 744's sort-key rule, now general:
   `sort(mut self, by: T -> lends K)`, `min(by:)`, `max(by:)`.
5. **Holders.** `s.f(0)`, with `f: Int -> lends List<Int>` a field, is lent from `s` and the
   argument; `s` is itself lent from the closure's captures when the closure is not `move`, so
   the chain reaches them (R6).
6. **One type for several closures (769).** The set type is `-> lends` if any member is. A
   member that returns owned values fits a `-> lends` slot (an owned value can always be treated
   as lent); a lending one never fits an owned slot.
7. **Generic results.** A fn type with result `T` says nothing about `T`'s storage; a lend comes
   only from `lends`, never from instantiation (766: no lends in types).
8. **Generators.** A generator yielding `f(x)` for a lending `f` yields lent items:
   `yields lends T`, per-iteration as R05.9 already says.
9. **Escaping.** A fn returning `move x => ...` with a lending result is fine: callers' results
   borrow the returned closure. A non-`move` closure still can't outlive its variables (R8).

## Limits, chosen

- **Read lends only.** No `-> lends mut T` in fn types: a closure handing out writable places
  into its captures is a second way to write them; no corpus or std use.
- **Sources are coarse.** All captures and read arguments, not a subset. Precision would need
  named sources in fn types (`lends(x)`), a new thing to learn for no observed use.

## Cases to add

- lent result freezes captures (have: `closure-b-lent-result-keeps-capture-lent`);
- lent result reads live (have: `closure-b-lent-result-reads-live`);
- lending closure into an owned fn type: E0603 in the lambda;
- `sort(by: i => names[i])` with no clone: ok;
- callee returning `by(x)` without `lends(by)`: E0603;
- `move` closure result keeps the closure: E0602 on moving it;
- set type with one lending member.
