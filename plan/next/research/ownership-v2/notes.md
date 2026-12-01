# Ownership v2: working notes (blind design, before comparing with spec ch. 5)

- Results: owned by default, `lends(p)` names the params lent from. A `lends` result whose type is
  plain at the call is a copy and holds nothing. Replaces the implicit per-T rule (758).
- Generic lent-ness lives in type arguments: a lent mark on a type argument (`List<Str>` walked
  yields items of type `lent Str`). `Seq<T>`'s `T` is the item type including its mark, so
  generic code moves `T`s and the result carries the mark: `xs.collect()` of a `List<Str>` is a
  list of lent `Str` (lends `xs`), of `xs.map(f)` an owned list. Rust's `Vec<&T>` vs `Vec<T>`,
  with marks instead of reference types. Open: syntax for a mark in impl headers; whether marks
  may appear in user struct fields (views already hold lent values).
- Yields: like results, `yields T` owned, `yields lends(p) T` lent from p (outlives the
  iteration while p is frozen); a generator lending its own locals yields iteration-scoped items.
- Removal: `pop`/`remove`/`drain(mut self)` move out; `mut` params never lend implicitly.
- Params: read (default), `mut`, `var` (take). A `var` arg at an owned local's last use moves.
- Closures are anonymous structs of their captures: plain if all captures plain, owned if they
  own heap captures (Clone if each capture is), lent if any capture is a lend. Lent captures are
  borrowed per call (keeps `inc(); print(cnt); inc()`). Open: owned writable state (FnMut-like).
- Trait methods declare receiver/param modes per method; impls match exactly. Operators read
  (`add(self, other)`), compound operators write (`add_assign(mut self, other)`).
- Places: `-> lends mut T` from any method, block bodies via `lend mut place` (covers `last`).
- `clone` on a type plain at the instance lowers to the value; no `clone` instance.
