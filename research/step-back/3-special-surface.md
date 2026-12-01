# 3. A smaller special surface: roles, decorators, special fn kinds

Status: proposal plus research to do, 2026-11-30. Scope: language and std.

## What it looks like today

**36 roles.** A role is how std tells the compiler "this trait or fn is the one you call for X"
(`@role(show)`). It keeps std unprivileged: the compiler knows a role, not a name. Grouped:

| Group | Roles |
|---|---|
| Literals and syntax | `str_literal`, `range_literal`, `interpolation`, `tuple`, `list`, `str`, `map`, `array`, `pack` |
| Protocols the compiler calls | `option`, `show`, `print`, `write`, `iteration`, `convert`, `from_int`, `range_bounds`, `endpoint`, `cuts` |
| Domains | `positions`, `order`, `counted` |
| Field walks and enums | `derive_fields`, `fields`, `variant_check`, `variant_tag` |
| Tools | `trace`, `recipe`, `todo`, `random`, `uniform`, `interactor`, `memo_table` |
| Structure | `prelude`, `core`, `plain` (new, for `Copy`) |

**Decorators used in std:** `@test` 360, `@lint` 145, `@role` 49, `@get` 46, `@operator` 18,
`@index` 8, `@aka` 6, `@stress` 5, `@was` 4, `@fast` 4, `@derive` 3, and 11 used once or twice:
`@word`, `@structural`, `@same_keys`, `@pattern`, `@on_unimplemented`, `@on_destructure`,
`@input`, `@coerce`, `@member`, `@literal`, `@memo_table`.

**Special fn kinds in the IR:** `FuncKey` has `Main`, `Case` (the code under `@!multitest`),
`Decl`, `Ctx` (a copy of a `uses` fn per set of context values), `Lambda`, `Const`. `Ctx` and
`Case` each have their own path through lowering and link.

## Assessment

The role mechanism is right. The count isn't the problem by itself; the problem is that each
role is a special case somewhere in check or lower, and single-use decorators are each a
small language feature with one user.

## What I'd change

1. **Tool roles leave the compiler.** `trace`, `recipe`, `todo`, `random`, `uniform`,
   `interactor` (and maybe `memo_table`) are used by tools: the debugger, stress, the judge.
   The compiler should only list them (`program.entries()` by role) and never type-check them
   specially. That moves 6-7 roles out of check and link.
2. **Collapse families.** `show`/`print`/`write` are likely one output protocol. The nine
   literal roles could be one `literal` role keyed by literal kind. `derive_fields`/`fields`
   become one language feature with bounds (decision 756).
3. **Justify or remove each single-use decorator.** For each: who uses it, could it be a trait,
   a role or plain std code. My guess is half go.
4. **Research: `uses` contexts as generic parameters.** A context value (R09.1.4) behaves like
   an implicit compile-time parameter. If it can be one, `FuncKey::Ctx` and its link path go
   away and contexts get generics' checking for free. I haven't verified this; it's the first
   thing to research.

Target: about 20 roles, every decorator with at least two std uses or a spec reason, one fewer
`FuncKey` variant.

## Cost and timing

After phase 1, as part of the "language and std coherence" work you listed. Each step is a
decision entry plus spec, std and compiler edits; none is architecture-breaking.
