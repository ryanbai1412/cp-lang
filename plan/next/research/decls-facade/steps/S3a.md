# S3a. Item declarations

## Inputs

`front/answers.rs` already has a value cutoff for `SignatureOf`, but
it calls `ItemRowsOf` and `declared` to produce the answer. A std item
can gain rows when the program introduces record shapes. In particular
the std answer alone cannot answer every program's core item.

`collect::layer` registers names and synthetic forms before making
views. Top domains need those views, sets need field types, defaults
need sets, trait uses need defaults, and `type_of(f)` in an impl head
needs the function's signature. Derived impls also depend on other
impls. Keep diagnostics in declaration order through this transition.

## Sequence

1. Share the conversion context for a written type across the
   declaration builders. Give each use its own set counter. Bodies
   read scoped axes, aliases substitute arguments while retaining
   the caller's outer parameters and slot cursors. Check alias cycles,
   field defaults, editor targets and the std artifact round trip.
2. Replace the module scan in `program_struct` with a keyed owner and
   form lookup. Its owner must be available before `SignatureOf` or
   a struct head that reads another struct will cycle. Derive the
   owner index from item identities and row ordinals. Cover enum
   variants, local structs, duplicate names and renumbering.
3. Feed heads, defaults and function declaration builders from keyed
   scope and type tables. Compare the complete signature with the
   collector including errors and generated rows before switching
   each consumer. Keep the set lattice in S3b and the decisions
   about overlapping impls in S4b.
4. Check alias reference edges across rest types and cycles. Exercise
   four and five optional mutable arguments with and without writes.
   Avoid enumerating exponentially many copies for unused call shapes.

## Gates

Run the driver declaration, front equality, std group, row order and
early cutoff tests, items tests, and affected conformance cases. Compare
the frozen compilers with the runbook's same-ir gate. Check arch and
work after moving each consumer. An edit to an unrelated item's type
must leave the queried struct's head cached.
