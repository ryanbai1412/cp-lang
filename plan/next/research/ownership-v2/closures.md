# Closure ownership

Status: decided, model B (decision 768, Ryan 2026-12-01), plus decision 769. Normative text:
spec ch. 5 §10 (R05.10.1 to R05.10.17). How B was chosen: `closure-enumeration.md` (56 uses,
E1 to E11), `closure-proposals.md` (four proposals scored). Principles: simple, it just works,
no surprises; simple wins when they conflict.

## The model

A closure uses outer variables in place, as if its body were written at each call. If it needs
to outlive them, write `move` and it takes them.

- **In place.** Reads see the current value and writes change the variable. A `let` or plain
  parameter is copied in, which nobody can observe; a `var` is never snapshotted.
- **Never frozen.** The closure holds variables, not values, so the owner may read, write and
  reassign them between calls. Each call, and each use of a value holding the closure (struct
  field, view, generator value), uses them at that moment; a conflicting borrow during that use
  is an error (R10).
- **Scoped.** It can't be returned or stored past those variables, and they can't move while it
  lives (E0603, E0607).
- **`move`.** `move x => ...` / `move fn f()` copy plain captures and move owned ones in. The
  closure owns them, goes anywhere, moves as a whole and only reads what it owns (E0609).
- **No `Clone` on fn values.** Closures with no heap captures copy implicitly; owning ones move.
- **Kept by callees only through `lends`.** `fn filter(self, p: T -> Bool) -> lends(self, p) ..`.
- **Several closures, one type** lower to an enum of exactly those closures (769).

## Why each rule

- **In place, not captured values:** about 300 corpus nested fns write outer state, about 220
  have the owner use it between calls, and Mo's, Euler-tour hooks and parallel binary search
  share written state across sibling callbacks. All of that is natural only in place.
- **Never frozen:** the live segment-tree formula (`d => turn[d]`, then write `turn`, then
  `refresh`), the sweep tracker and a generator holding `prune` all keep a closure while the
  owner writes what it reads. Freezing broke them (proposal D). Nothing can dangle: the closure
  re-reads whole variables at each use, and those variables can't move while it lives.
- **Explicit `move`:** escaping is rare, and when it happens ownership changes. Writing it keeps
  "no surprises": a reader sees where a closure takes its data.
- **`move` closures only read:** a fn type doesn't say whether a call writes. A callee holding
  a writing closure as a read parameter could call it re-entrantly (pass it to itself) while an
  outer call iterates its state. Rust needs `FnMut` for this; we keep one fn type and spell
  changing state as a struct, which corpus code never needed.
- **No fn `Clone`:** cloning a closure would deep-copy captures the clone site doesn't show.
- **Calls checked from signatures:** a closure argument is reached only through calls, one at
  a time, so a call checks its other arguments against the closure's captures (R05.10.3) and
  never needs the callee's body.

## What contest code does with closures

Counted over the corpus (1,570 solution files) and std on 2026-12-01:

- **Arguments, overwhelmingly.** About 2,960 lambdas, nearly all passed straight to a call:
  sort keys, `min(by:)`, `bsearch` predicates, `map`/`filter`, segment tree operations.
- **Nested fns that write outer state.** 137 files have a nested `fn`, and the dominant shape is
  a DFS that writes the enclosing scope's arrays and counters (`branch[depth] += 1`, `ans +=`),
  with that scope reading and writing the same variables between calls.
- **Named lambdas.** 46 `let f = x => ...` bindings, used locally.
- **Stored in structs.** 4 fn-typed fields in the corpus and 95 in std, nearly all an
  operation handed to a constructor: a heap's comparator, a segment tree's `plus`, a sliding
  window's `add(mut S, T)`. Std's stateful callbacks (`mo`'s `add`/`undo`/`reset`,
  `parallel_bsearch`'s `apply`) are parameters, not fields.
- **Returned, or kept in a container.** None in the corpus.

So the design must make the first two free and frictionless, support the third and fourth
without surprises, and may make the last one cost a little ceremony.

## Known costs

- **The Dijkstra bug compiles:** `Heap(by: v => dist[v])` then `dist[3] = 0` reorders keys under
  the heap. A lint flags a heap or ordered set keyed by a closure over data written while it lives.
- **Effectful lazy views:** `(0..n).map(_ => read())` re-runs reads each time it is read. A lint
  flags reading such a view twice.
- **Deferred:** non-local `return` from callbacks (decision 126), call-once closures that
  consume a capture, owned closures with changing state.

## Conformance

Cases named `closure-b-*` in `spec/conformance/core-05/` cover the uses and error cases above;
cases needing `move` or 769 carry a `gap:` line until p1.7.3 implements them.
