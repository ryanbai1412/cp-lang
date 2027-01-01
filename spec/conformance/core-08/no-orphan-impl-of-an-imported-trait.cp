// expect: E0501
// rule: 08.5.2
// A trait brought in by `use` is not declared here, so this is an orphan.
use std.algebra.{Ones}
impl Ones for F64: // <- here
    @get fn ones() -> F64 = 0.0
