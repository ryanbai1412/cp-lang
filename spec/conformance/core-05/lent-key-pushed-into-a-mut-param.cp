// expect: E0603
// rule: 05.7.9
// A `mut` parameter's storage is the caller's, so a value lent from `by` can't go in it.
fn keys(names: List<Str>, by: Str -> lends Str, mut out: List<Str>):
    for s in names: out.push(by(s)) // <- here
var out: List<Str> = []
keys(["a"], s => s, mut out)
