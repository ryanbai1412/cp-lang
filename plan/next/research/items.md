# Research: items (names, modules, signatures, impls, roles)

## Owes

- `lang.std-ordinary`: no stage branches on a std name; powers come from roles and the intrinsic table.
- `lang.user-libraries-equal` (J10): a user library declares anything std does with the same effect.
- `std.user-impls-honoured`: a user `Ord`/`Hash` impl is honoured by every std fn.
- Feeds `editor.features` (definition, references, rename into std) and `front.check-latency`.

## Today

- Crate `cpl-next-decls`, 14.5k lines (crates/cpl-next-decls/src/lib.rs: "contract 2"). Largest files:
  `decls.rs` 2,225, `decls/collect.rs` 1,700 (at the file cap), `tyconv.rs` 1,450, `impls.rs` 1,394,
  `synth.rs` 1,009 (desugared bodies), `forms.rs` 942, `views.rs` 843.
- Contract: handbook/design/next/contracts/02-declarations.md. It names two queries owned only
  here: `lookup_member` and `solve`. Code: `Impls::lookup_member` (`decls/impls.rs:344`) and
  impl choice (`impls.rs:400 impl_choices`, `584 best`, `653 choose`, `664 holds`). The checker
  still keeps its own member table read (`cpl-next-check/src/member.rs:32 member_of` over a
  `HashMap<Sym, FnId>`) and its own bound solver (`cpl-next-check/src/oblige.rs:51 solve`),
  so "no consumer resolves a member by its own search" is not literally true.
- `Decls` (`decls.rs:617`) is one wide struct with about 40 accessor methods
  (`operator_fn`, `literal_trait`, `domain_getter`, `iteration_walk`, `memo_word`, ...): a
  grab-bag API rather than the contract's `ModuleDecls` / `Interface` split.
- **Roles:** `Roles` (`decls.rs:442`) is a closed list of 27 `Option<Id>` slots (option, print,
  write, trace, iteration, recipe, cut, domain, order, convert, from_int, counted, bounds,
  endpoint, interpolate, pack, interactor, derive_fields, variant_check, variant_tag, todo,
  fields, memo_table, random, uniform). std uses 34 distinct `@role(..)` words
  (`grep -rhoE '@role\([a-z_]+' std`). A role is found by name in `Role::ALL`
  (`collect.rs:1047`). One slot per role means a user library cannot supply a second
  `Optional` or `print`; it can replace std's only if std's is absent.
- **Std-name branching:** string literals naming std types appear once outside tests in all
  compiler crates (`cpl-next-check`: 1; decls, own, lower, link, opt, cpp, engine, interp: 0).
- **Ids and names:** `ItemNo` from an append-only interner; `Sym` = SipHash of the text
  (contract 02 "Ids", "Names"); no `Ord` on either; tested by renumbered seeding.
- **Std groups:** contract 02 "Std groups" describes per-group building. Since commit
  632725464 (this session) production builds std in one pass; `StdGroupDecls`, `DbStd`,
  `prepare_by_groups`, `prepare_group` are now used only by tests
  (`crates/cpl-next/src/tests/std_groups.rs`) and the compiler warns they are dead.
- Errors: per-item `ItemErrors` (`decls.rs:512`), reported only when a program reaches the item.

## Measured

- `cpl-next --check` of `print(1)`: 0.79 s / 1.00 s wall, 234 MB RSS (two runs, release).
  Earlier profile this session: std declarations are most of it (3.0 s before the one-pass
  change, 1.4 s after, then 0.70 s). Target `front.check-latency` 150 ms.
- Unit tests in decls: see the check note for the test-shape problem; equivalence and
  renumbering tests exist in `crates/cpl-next/src/tests/`.

## Defects

1. Std declarations are rebuilt from text on every process start; no persisted snapshot. This is
   the main term in `print(1)` latency.
2. Grouped-std code is dead in production (4 items above) but still described by contract 02.
3. Member lookup and bound solving are split between decls and check.
4. `Decls` is a wide grab-bag; consumers reach into fields (`Keyed<FnId, FnDecl>` etc.).
5. Roles are single-slot and closed: fine for `lang.std-ordinary`, unproven for
   `lang.user-libraries-equal` (no case declares a role from a user library; to verify).
6. `collect.rs` sits at exactly the 1,700-line cap.

## Decisions

- SipHash `Sym` (decision 730) and order-free ids: hold; they make answers mergeable.
- Std groups for incrementality: superseded by measurement. One pass costs less than the
  group merge, and std edits are rare outside std work.
- Roles instead of names: holds; it is how `lang.std-ordinary` is met.

## Questions for design

1. Std snapshot: serialize std's declarations at build time (embedded bytes, loaded in ms), or
   keep a long-lived process (LSP, case runner) and accept CLI cost. The 150 ms CLI target forces
   the first or a much faster build.
2. Whether `solve`/`lookup_member` move wholly into items, with check calling them only.
3. Role model for user libraries: multiple providers with module-scoped resolution, or one per
   program with an error on a second. Needs a product answer from J10.
4. Replace the `Decls` grab-bag with a narrow query interface (per module + interface hash).
