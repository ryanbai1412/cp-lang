# Ownership v2: what changed and why

This note explains how ownership v2 (decision 763) differs from the model we had through
decisions 755–761. It is written to be read start to finish; the normative rules live in
spec chapter 5 and the full design in `design.md` next to this file.

## What stays the same

The foundation hasn't moved. Plain values such as `Int`, `Bool` and ranges copy freely. Heap
values such as lists, strings and maps have exactly one owner, and the only way to duplicate
one is to write `.clone()`. Parameters still come in three modes: a plain parameter is lent
for reading, `mut x` lends the caller's place for writing, and `var x` takes ownership of the
argument. Calls are still checked from the callee's signature alone, never its body, and each
generic body is still checked once, where it is defined.

What changes is how much a signature can say. The old model had a small vocabulary and filled
the gaps by inference and special cases. Implementing it in p1.7 showed the cost: std needed
138 extra `.clone()` calls, 107 extra `Clone` bounds and several one-off rules. v2 lets the
signature state the things the old model had to guess, and everything else follows from that.

## Results are owned unless they say otherwise

Under the old rules a generic result was assumed to borrow from its arguments whenever it
mentioned their type parameter. If `heads<T>(xs: List<T>) -> List<T>` returned a `List<T>`,
the compiler concluded that the list might hold pieces of `xs`, so `xs` stayed lent for as long
as the result lived. This was true even when the body cloned every element. Nothing in the
signature could say "this result is fresh".

v2 turns that around. A result is owned by default, and a function that returns a borrow says
so: `-> lends T` borrows from its parameters, and `-> lends(a, b) T` names exactly which ones.
`mut` and `var` parameters never lend a result implicitly either, so `xs.pop()` simply hands
back an owned value. The signature is now the whole story, and a reader learns what a call
borrows without looking anywhere else.

## Generic types remember where they came from

Owned-by-default raises an obvious question. What about a generic function that really does
return the caller's items, such as `filter` followed by `collect`? Copying every item would
be wasteful, and forcing the author to write `lends` everywhere would be noisy.

The answer is the one genuinely new idea in v2: a type argument carries a mark saying whether
it is owned or lent, and from which arguments. When you walk a `List<Str>`, the items have
type "`Str`, lent from `xs`". A generic function that builds a list from those items gets back
a list whose element type still carries the mark, so the result borrows `xs`, and the compiler
knows this from types alone. The function body never sees the mark, so it is still checked
only once.

In practice this means `xs.filter(p).collect()` returns a list that borrows from `xs`, with no
copy. `xs.map(f).collect()` returns an owned list, because `f` computes new values. And
`xs.cloned().collect()` is an explicit deep copy that you can see in the code. When the same
type argument comes from several arguments, it borrows from all of them. When a `mut`
argument's type mentions it, that argument ends up borrowing from all of them too. A call that
would make items borrow from an argument it consumes with `var` is rejected, because those items
would outlive their source.

## Loop items follow the generator

The old model said every loop item is lent for one iteration only. That is safe, but it means
you can't keep an item past its iteration, for example remembering the best row seen so far,
without cloning it. It also means a generator that computes fresh values, such as `map`, can't
give them to the loop by value. They had to be copied out as well.

In v2 the item takes whatever kind the generator yields. A generator declared `yields T` hands
out owned values: computed results, or elements removed by `drain`. These move into the loop
variable, which can keep them. A generator declared `yields lends T` lends items from the thing
being walked, and the lend lasts as long as the item is used rather than ending with the
iteration. So `best = row` now compiles, and the list simply stays borrowed, and can't be
changed, while `best` is alive. A generator still can't lend out its own local variables,
because those disappear when it moves on.

## Methods can return writable places

The old model let only special "lender" functions return something the caller could write
through, which is why `xs.last() += 5` needed special handling. In v2 any method can return a
writable place with `-> lends mut T`. `last`, `top`, `get_mut` and similar methods become
ordinary library code.

## Closures are honest about what they hold

The old spec called function values plain, but a closure that has captured a heap value is not
plain: copying it would copy or share that value. That mismatch caused wrong rejections and
blocked things like a queue of closures.

In v2 a closure is treated as an anonymous struct of its captures. If everything it captured is
plain, the closure is plain. If it owns heap data, it is an owned value that moves like any
other. If it borrowed something, it is lent and can't outlive what it borrowed. A closure that
writes to its captures is limited to being called where it was made. It can't be stored or
returned, because that would let two writers reach the same place.

## Traits choose modes per method

Previously a trait fixed one parameter mode for all of its methods' implementations, so an
operator like `+` on big integers or matrices could never consume its operand and often had to
clone. In v2 each trait method declares its own modes. `add(self, o)` reads its operands and
`add_assign(mut self, o)` writes into its receiver, which covers both the natural and the
efficient spelling.

## Small fixes that fall out

Two smaller changes complete the picture. Calling `.clone()` on a type that turns out to be
plain, such as a generic `T` that becomes `Int`, now compiles to the value itself, instead of
creating a trivial clone function for each such type. And storing into an element of a
container, as in `b[0] = x`, is checked as a store into the container itself, which closes a
soundness hole: the old model could let a borrowed `x` end up inside a longer-lived `b`.

## What it buys us

Validating by hand against every workaround the old p1.7 added to std, the 138 extra clones
drop to about 28 and the 107 extra `Clone` bounds drop to about 20. Of the clones that remain,
14 cost nothing at plain types and the rest copy data the algorithm genuinely needs twice.
Contest code from the corpus is essentially unchanged. One known cost: `xs.filter(p).collect()`
followed by modifying `xs` is now an error for lists of heap values. You fix it by writing
`.cloned()`, which makes the copy visible. These numbers are paper estimates; the real counts
come once the new checker runs.
