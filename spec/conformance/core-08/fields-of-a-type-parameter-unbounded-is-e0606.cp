// expect: E0606
// rule: 08.2.13
// A walk with no field-wise bound may only move, lend or count its fields: showing one asks
// for a bound, whatever type a call passes.
fn show_each<T>(x: T):
    for f in fields(x): print("{f}")  // <- here
show_each((1, 2))
