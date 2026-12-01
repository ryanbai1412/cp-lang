# Closure ownership, from scratch

Status: proposal, part of ownership v2 (`whats-new.md` tracks it against decisions 755–761).
This note designs closure ownership from the requirements and from how contest code actually
uses closures. The current spec (ch. 5 §10) is compared only at the end.

## The model in four lines

1. A closure uses outer variables in place, as if its body were written inline at each call:
   reads see the current value, writes change the variable.
2. So it can't outlive what it uses: call it and pass it down, but don't return it or store it
   anywhere that lives longer than those variables.
3. A closure that writes a variable can only be called or passed, never stored.
4. A closure that leaves the scope of a variable at that variable's last use takes the variable
   with it (a move); such a closure moves and is never cloned.

[closure-model.md](closure-model.md) checks these lines against every edge case and the corpus,
and proposes a simpler model B (no freezing, no local kind).

Everything below is how these four lines are implemented and why they are sound: copying a
`let` is invisible, and plain closures copy freely.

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

## Requirements

1. **C1 Stateful helpers just work.** A nested fn can read and write the enclosing scope's
   variables, and the scope can use those variables freely between calls.
2. **C2 Arguments are free.** A closure passed to a call costs nothing at run time (no
   allocation, no indirection after monomorphization) and needs no annotation.
3. **C3 Stored operations work.** A closure can be handed to a constructor and kept in a field.
4. **C4 Sound.** No two live writers of one place; nothing outlives what it borrows; no hidden
   sharing of heap values.
5. **C5 Signatures suffice.** Checking a call reads the callee's signature, never its body.
6. **C6 Costs are visible.** Copying a closure never copies heap data behind your back: a
   closure is never deep-cloned, so every heap copy is a written `.clone()` of a named value.
7. **C7 One concept, not three.** No closure trait hierarchy in user code if the uses above
   don't need one.

## The model

A closure is a value made of its captures. How each captured variable gets in depends only on
what the closure body does with it and where the closure is made:

| The body... | Capture | Example |
|---|---|---|
| reads a plain `let` | copy | `k` in `x => x + k`, `let k = 3` |
| reads a plain `var` | read lend (live: each call sees its current value) | `k` in `x => x + k`, `var k` |
| reads an owned heap local at its last use | move | `base` in `x => x + base[0]`, returned |
| reads any other variable | read lend | `adj` in `v => adj[v].len` |
| writes a variable | write access, taken per call | `cnt` in `() => cnt += 1` |

A copy is used only where nobody can tell it from a live read: a `let` never changes, so
copying it is just how the read is implemented. A `var` is never silently snapshotted, since a
closure that kept the old value after `k += 1` would be JavaScript's loop-closure bug; to
capture the value as it is now, write `let k0 = k` and use `k0`. If the owner writes a read-lent
`var` between calls (`f(); k += 1; f()`), the capture is taken per call like a write, and the
closure is local (below).

What the closure value then is follows from its captures, exactly like a struct's fields:

- **Plain** if every capture is a copy: copies freely.
- **Owned** if it moved in a heap value and lends nothing: moves like a `List`, may be
  returned or stored anywhere. It is move-only: it has no `Clone`, because a deep copy of
  state inferred from the body would be a cost the clone site can't show (C6). To get two,
  clone the data and build a second closure (`let s2 = seen.clone(); let g = x => s2.has(x)`).
- **Lent** if it has a read lend: a value lent from those variables. It may be copied (many
  readers are fine), bound, passed and kept in locals or structs built in the same scope, but
  not returned or stored past its sources, and its sources are frozen while it lives.
- **Local** if it writes a capture, or reads a `var` that the owner writes while the closure lives: it holds no lasting borrow. Each call takes write access to
  the captured variables for that call alone, so the owner reads and writes them between calls
  (C1). It may be called and passed as an argument, but never cloned, stored, returned or
  passed to a `var` parameter.

Why a writing closure must stay local: a clone or a stored copy would be a second writer to the
same variable (C4), and copying the variable instead would silently split the state. And the
per-call access can be checked only in the frame that owns the variable, where every call is
visible as a short write. Keeping the closure there is the price of C1.

## Calls and signatures

- **Passing a closure** to a read parameter lends it for the call. The callee may call it as
  often as it likes but can't keep it (R4), so every closure argument is inlined and free (C2).
  During the call the closure's captures count as accessed: its write captures are exclusive
  for the whole call, so `go(mut a[l], () => a[0] += 1)` is an error at the call (R10).
- **Keeping a closure** needs a parameter that keeps its argument: a constructor's, or a `var`
  parameter.
  Passing an owned or plain closure moves or copies it in. Passing a lent one makes the built
  value lent from the same sources. Passing a local (writing) closure is an error with the fix
  spelled out: pass the state explicitly, as std's `Tracked(state, add: (mut S, T) -> ())` does.
- **An opaque fn value** (a fn-typed parameter or field) has unknown captures, so in a body it
  is treated like an opaque `T` without `Clone`: it moves, and calling it reads it. No fn value
  implements `Clone`: copyable closures copy implicitly, owning ones only move, and the corpus
  never needs a second copy of an owning closure.
  A closure whose concrete type the body knows keeps its exact kind, so `let g = f` copies a
  plain lambda.
- **Results.** A fn returning a closure returns it owned unless the signature says `lends`
  (`fn by_dist(d: List<Int>) -> lends(d) (Int -> Int)`), the same rule as every other result.

Everything a call needs is in the signature (C5): parameter modes say whether the callee may
keep the closure, and the caller knows the closure's kind from the closure itself.

## Examples

```python
var seen: [V]Bool = false
var order: List<V> = []
fn dfs(v: V):                       # writes seen, order: local
    seen[v] = true
    for w in adj[v]: if not seen[w]: dfs(w)
    order.push(v)
for v in V: if not seen[v]: dfs(v)
print(order.len)                    # fine between calls
```

```python
let h = Heap<Int>(by: v => dist[v]) # lent from dist
dist[3] = 0                         # error: dist is frozen while h lives
```

That second program is Dijkstra written the tempting way, and it is wrong in every language:
the heap's order breaks when `dist` changes under it. The error points at the real bug; the
idiom is a heap of `(dist, v)` pairs.

```python
fn adder(xs: List<Int>) -> (Int -> Int):
    let base = xs.clone()
    x => x + base[0]                # base moves in at its last use: owned, returnable
```

## Lowering

A closure argument is monomorphized into its callee (one instance per lambda type), so it is a
direct call. A stored closure's field type stands for the set of closures that flow into it
(the existing devirtualization by closure sets); a set of one is a direct call. Per-call write
access is the captured variables passed by pointer for the call. A local closure needs no
environment object at all.

## Alternatives

| Option | Verdict |
|---|---|
| Rust: `Fn`/`FnMut`/`FnOnce` traits, `move`, lifetimes on stored closures | three traits and lifetimes for uses the corpus doesn't have; fails C7 |
| Swift: non-escaping by default, escaping closures box captures by reference | escaping needs reference counting and shared mutable boxes; fails C2/C4 |
| All closures second class (never stored) | loses std's 95 stored operations; fails C3 |
| All fn values plain (old spec) | false once a closure owns heap: wrong rejects, no closure queues; fails C4/C6 |
| Explicit capture lists (`[move base, var n]`) on every closure | ceremony on 2,960 lambdas for a choice the body already implies |
| Writing closures borrow for their whole life | breaks the DFS shape: the owner can't touch its own counters; fails C1 |

The Rust distinction that matters, `FnMut` with owned state, is the one thing this model lacks.

## Open questions

1. **Owned mutable state** (a counter closure that owns `var n` and is returned): include as a
   closure whose calls need `mut` access to the closure, or keep it as a struct with a method?
   Lean: struct, until a real program needs it; adding it later only accepts more programs.
2. **Diagnostics.** Each closure error should name the capture that decides the kind: "`inc`
   writes `cnt`, so it can't be stored; pass `cnt` explicitly".

## Against the current spec (ch. 5 §10)

Kept: lambdas and nested fns are one thing; per-call borrowing of captures; moves at last use
(decision 759); closure arguments are free. Changed: fn values are no longer called plain; an
owned closure moves like any heap value but is never cloned; an opaque fn value is treated like an
opaque `T`; a writing closure is local (the spec called it lent and let it go into local
structs, which per-call access can't support).
