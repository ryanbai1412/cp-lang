# Ownership v2: the proposal against what we last decided

This is a living diff. On one side is the model we last decided, decisions 755–761. On the
other is the ownership proposal as it stands today: decision 763, place pairs (764) and every
later amendment. Whenever the proposal changes, this note changes with it, and the log at the
end records what moved. The normative rules live in spec chapter 5 and the full design in
`design.md` next to this file.

## What stays the same

The foundation hasn't moved. Plain values such as `Int`, `Bool` and ranges copy freely. Heap
values such as lists, strings and maps have exactly one owner, and the only way to duplicate
one is to write `.clone()`. Parameters still come in three modes: a plain parameter is lent
for reading, `mut x` lends the caller's place for writing, and `var x` takes ownership of the
argument. Calls are still checked from the callee's signature alone, never its body, and each
generic body is still checked once, where it is defined. Lends still never appear inside a
type: a borrow lives on a value or a binding, and it ends within the caller's block.

What changes is how much a signature can say. The old model had a small vocabulary and filled
the gaps by inference and special cases. Implementing it in p1.7 showed the cost: std needed
138 extra `.clone()` calls, 107 extra `Clone` bounds and several one-off rules. The proposal
lets the signature state the things the old model had to guess, and everything else follows
from that.

## Results are owned unless they say otherwise

Under the old rules a generic result was assumed to borrow from its arguments whenever it
mentioned their type parameter. If `heads<T>(xs: List<T>) -> List<T>` returned a `List<T>`,
the compiler concluded that the list might hold pieces of `xs`, so `xs` stayed lent for as long
as the result lived. This was true even when the body cloned every element. Nothing in the
signature could say "this result is fresh".

The proposal turns that around. A result is owned by default, and a function that returns a
borrow says so: `-> lends T` borrows from its parameters, and `-> lends(a, b) T` names exactly
which ones. A lent result is always a place inside those parameters, such as an element or a
field. `mut` and `var` parameters never lend a result implicitly either, so `xs.pop()` simply
hands back an owned value. The signature is now the whole story, and a reader learns what a
call borrows without looking anywhere else.

## Generic code copies borrowed items it keeps

Owned-by-default raises an obvious question. What about a generic function that builds a new
container out of the caller's items, such as `filter` followed by `collect`?

The answer is that it copies them. Generic code that walks a sequence sees each item as lent,
and a container it builds must own its elements, so `collect`, `partition`, `unzip` and
friends clone each item they keep and carry a `Clone` bound. At plain types such as `Int`,
tuples of `Int` and `Mod`, the copy is the value itself and costs nothing, which covers most
contest code. At heap types such as `Str` or `List<Int>`, every kept item is deep-copied, as
C++'s `copy_if` would. The cost is visible: the `.clone()` is written in std's code and the
bound is in the signature. A function that hands back one item, such as `min`, `find` or
`last`, doesn't need to copy when it is called on a list: it returns `-> lends T`.

We considered avoiding those copies by putting lends into types: walking a `List<Str>` would
give items of type "`Str`, lent from `xs`", and `xs.filter(p).collect()` would return a list
of pointers into `xs`. That is a lifetime system: it raises lifetime questions for `mut`
parameters, struct fields and trait impls, it doubles generic instances against the 32 KB C++
limit, and it turns `ys = xs.filter(p).collect(); xs.push(..)` into a borrow error. Counting
std site by site, it would save 43 clones (about 18 single items, 10 pair and window adapters
and 9 new containers), all of them free at plain types. That isn't worth a lifetime system,
so the proposal leaves it out. Adding it later would only remove copies, so we can revisit it
if real programs show the copies hurt.

## Loop items follow the generator

The old model said every loop item is lent for one iteration only. That is safe, but it means
you can't keep an item past its iteration, for example remembering the best row seen so far,
without cloning it. It also means a generator that computes fresh values, such as `map`, can't
give them to the loop by value. They had to be copied out as well.

In the proposal the item takes whatever kind the generator yields. A generator declared
`yields T` hands out owned values: computed results, or elements removed by `drain`. These move
into the loop variable, which can keep them. A generator declared `yields lends T` lends items
from the thing being walked, and the lend lasts as long as the item is used rather than ending
with the iteration. So `best = row` now compiles, and the list simply stays borrowed, and
can't be changed, while `best` is alive. A generator still can't lend out its own local
variables, because those disappear when it moves on.

## One name reads and writes a place

The old model let only special "lender" functions return something the caller could write
through, which is why `xs.last() += 5` needed special handling. In the proposal any method can
return a writable place with `-> lends mut T`.

A method can also come as a pair under one name: a read form `fn last(self) -> lends T` and a
`mut` form `fn last(mut self) -> lends mut T`. The call site picks the form from syntax alone.
It gets the `mut` form when the call is assigned to (`=`, `+=`), passed as a `mut` argument or
used as the receiver of a `mut` method, and the read form everywhere else. Indexing `xs[i]` is
the same rule applied to `at`. So there is no `get_mut`, `last_mut` or any other `_mut` twin:
`print(xs.last())` works on a read parameter and `xs.last() += 5` works on a `var` list.

## Closures are honest about what they hold

A closure is a hidden struct whose fields are the variables it uses. The old spec called every
function value plain, which is only true when every captured variable is plain. A closure that
owns a list is a heap value, so the old rule rejected `let g = f; g(1) + f(2)` when `f` owned a
list, and closures couldn't go into a `Deque`.

In the proposal each variable is captured one of four ways, and the closure's kind follows from
its fields. A plain variable such as `k` in `x => x + k` is copied in, and a closure with only
plain fields is plain and copies freely. An owned value moved in at its last use makes the
closure owned: it moves like a `List` but has no `.clone()`, so a closure is never deep-copied
behind your back; to get two, clone the data and build a second closure. A variable the
closure only reads, such as `adj` in `x => adj[x].len`, is lent: the closure holds a pointer,
can be copied (many readers are fine), freezes `adj` while alive and can't outlive it.

A variable the closure writes, such as `cnt` in `() => cnt += 1`, is not held at all between
calls: each call borrows `cnt` for that call alone, as if `cnt` were a hidden `mut` argument. So
`inc(); print(cnt); cnt = 10; inc()` compiles, and `cnt` is free between calls. The price is
that such a closure is second class: it can be called only where it was made, and never
cloned, stored or returned. A clone would be a
second writer to the same `cnt`, the aliasing "mutation XOR access" bans; copying `cnt` instead
would silently give each copy its own counter. And the write lend lasts only one call, which is
what lets `inc(); print(cnt); inc()` compile. The checker can see that only when every call
happens in the frame that owns `cnt`; once the closure is stored or returned, its calls happen
where nothing sees `cnt`'s owner. Stored mutable state is a struct with a method today; a
closure that owns and mutates its state (Rust's `FnMut`) is an open question.
The full from-scratch design, with the corpus counts behind it, is `closures.md`.

## Traits choose modes per method

Previously a trait fixed one parameter mode for all of its methods' implementations, so an
operator like `+` on big integers or matrices could never consume its operand and often had to
clone. In the proposal each trait method declares its own modes. `add(self, o)` reads its
operands and `add_assign(mut self, o)` writes into its receiver, which covers both the natural
and the efficient spelling.

One case is left to the optimizer. `a + b` on a big integer or matrix that is dead afterwards
could reuse `a`'s buffer, which Rust gets with a second impl for owned operands. Here a type
may later declare a consuming form beside the reading one, `fn add(var self, o: Self) -> Self`,
under the same name. Syntax can't choose between them, since `a + b` reads the same either way,
so the choice belongs to `opt`: `a + b` always means the reading form, and at `a`'s last use the
optimizer may switch to the consuming one. Both forms must compute the same value; the compiler
can't prove that, but the reference interpreter runs the reading form, so the differential
check catches an impl that breaks the contract. This is deferred until a benchmark wants it.

## Small fixes that fall out

Two smaller changes complete the picture. Calling `.clone()` on a type that turns out to be
plain, such as a generic `T` that becomes `Int`, now compiles to the value itself, instead of
creating a trivial clone function for each such type. And storing into an element of a
container, as in `b[0] = x`, is checked as a store into the container itself, which closes a
soundness hole: the old model could let a borrowed `x` end up inside a longer-lived `b`.

## What it buys us

Validating by hand against every workaround the old p1.7 added to std, about 70 of the 138
extra clones remain. 43 of those are the borrowed items generic code keeps, free at plain
types; of the rest, 14 cost nothing at plain types and the others copy data the algorithm
genuinely needs twice. `Clone` bounds drop by the same mechanisms; the exact count comes with
the std rewrite. Contest code from the corpus is essentially unchanged.

These numbers are paper estimates; the real counts come once the new checker runs.

## Copies are removed by the optimizer, not the type system

The old model had no stated policy here. The proposal has one: the language rules decide what
compiles and where a `.clone()` is written, and removing copies is the optimizer's job. An
optimization never changes what compiles, so a written `.clone()` is the worst case and the
real program is often cheaper. Lowering sees each concrete instance and runs four passes. A
clone of a type that turns out to be plain is the value itself. A clone of an owned temporary
that dies right after is a move, so `xs.map(f).collect()` moves the items `map` just computed.
And a clone of a borrowed item whose source outlives the copy, where neither is written while
the copy lives, becomes a borrow, which recovers most of what lends in types would have bought
without putting them in the type system. Finally, a clone out of an owned source at its last
use is a move out of it, so `xs.filter(p).collect()` with `xs` never used again copies nothing.

The split is structural, not a convention. Semantics stop at the ownership lowering, which
makes every written copy explicit and removes none. The passes live in the separate `opt`
stage, which can't report errors. The reference interpreter runs the unoptimized program while
the engine and C++ run the optimized one, so their agreement, already checked on every case,
tests every pass.

## Log of changes to the proposal

- 2026-12-01: decision 763 drafted (owned results, owned and lent yields, writable places,
  closures as capture structs, per-method trait modes, free clone on plain types, lends in type
  arguments).
- 2026-12-01: place pairs added (decision 764); `_mut` twins are banned.
- 2026-12-01: lends in type arguments dropped (decision 766, reversing 765); generic code clones the
  borrowed items it keeps.
- 2026-12-01: copies are removed by optimization passes, never by language rules, in the `opt` stage after semantics are fixed (decision 767).
- 2026-12-01: a consuming operator form (`add(var self, o)`), chosen by `opt` at the operand's
  last use, recorded as a deferred option.
- 2026-12-01: closure section reworded: a write capture borrows only during each call.
- 2026-12-01: closure ownership designed from scratch in `closures.md`: writing closures are
  local (callable and passable, never kept); opaque fn values are treated like an opaque `T`.
- 2026-12-01: closure captures of a plain `var` are live reads, never snapshots; only a `let`
  is copied. A `var` the owner writes between calls is captured per call (local closure).
- 2026-12-01: closures are never deep-cloned: one that owns heap captures is move-only, so
  every heap copy is a written `.clone()` of a named value.
- 2026-12-01: no fn value implements `Clone`; plain and read-lending closures copy implicitly.
- 2026-12-01: closures.md opens with the four-line model: closures use variables in place.
- 2026-12-01: proposed (awaiting Ryan): closure model B in closure-model.md; closures stay in their variables' scope and use them at each call, with no freezing and no local kind.
