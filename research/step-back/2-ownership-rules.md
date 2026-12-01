# 2. Fewer ownership rules in the language

Status: proposal, 2026-11-30. Scope: language (`spec/core/05-ownership.md`), with doc 1.

## What it looks like today

Ownership is the largest spec chapter: 1,124 of 6,231 core spec lines (18%). It has R1-R12 plus
a dozen unnumbered rules, and the chapter itself lists seven "sharp edges" errors and hovers
must explain:

1. `let` copies a plain element, lends a heap element, moves a variable.
2. The mode is not in the type: `xs.filter(p)` is lent, `Filter(xs, p)` owned.
3. Passing `mut seen` freezes it for the value's life; capturing it freezes it per walk.
4. A later use extends a lend, so an added `print` can break a write in between.
5. Declaration order matters for R8 (where a lent value may be kept).
6. A record gaining a heap field stops copying and starts moving.
7. Re-walking a `mut`-lent generator reruns it against changed state.

Rules that let a body or an instance leak into what callers see:
- **Generic values** (R05.2.2 + hidden copies): fixed by decision 755 (`T: Copy`).
- **A result holding a type-parameter argument lends it** (R05.5.3): fine. It follows from the
  signature and the caller's own types.
- **R10, a call touches what its callee captures, through any depth of calls.** Body-dependent
  by design: whether `f()` conflicts with a live lend depends on what `f`'s body writes.
- **Constructors:** generated ones move, custom ones follow R5. Two rules for one concept.

## What I'd keep

- Second-class lends: never in a type, no lifetimes. That's the core simplification over Rust.
- Mutation XOR access (R9), with disjointness proven from facts (`if i != j`, slices apart).
  CP code needs `swap(mut a[i], mut a[j])`.
- Value semantics with explicit `.clone()` (R2).
- Top-level `var`s as CP-style state (R10 stays; see below).

## What I'd change

1. **Signature says everything (in progress).** `T: Copy` (755) and `fields` bounds (756).
   After that, no ownership fact about a callee comes from its body except R10's effect summary.
2. **Make R10's effect summary visible.** Keep the rule, but treat each fn's "touches" set as
   part of its signature as far as tools go: computed per item from callee summaries (never from
   link), shown on hover and in `cpl explain`, and the error names the chain
   ("`outer` calls `clobber`, which writes `a`"). Decision 5.10 already rejected `mut fn`
   (a nested fn that writes captured state saying so); I'd keep that and rely on hover.
3. **One constructor rule.** Generated and custom constructors both take parameters per R5;
   drop the special "generated constructors move" wording if R5 already gives it.
4. **Sharp edge 6 (plain to heap):** you said no opt-in `Copy`. Keep it structural, add a hover
   badge ("plain: copies") and a lint for a struct that just lost plainness in a diff.
5. **Sharp edge 1 (`let` of an element):** keep the semantics, but the error for a later write
   must say "`x` borrows `xs[i]`; write `xs[i].clone()` or `xs.take_at(i)`". Today's messages
   say "`$rhs1`", an internal temp name.

## Goal and how we'd measure it

Every ownership rule decidable per item from callee signatures plus per-item summaries, and
each rule with one sentence a contestant can predict. Concretely: count numbered rules plus
exceptions in chapter 5 (today about 25) and sharp edges (7); both should go down, and no
rule mentions instances.

## Cost

Mostly spec and diagnostics work once doc 1 lands.
