// expect: E0302
// rule: 04.4.22
// A `List<Char>` is not one of the implicit conversions to `Str`, so passing one where a `Str` is wanted is a mismatch; `Str(cs)` converts it.
let cs = ['a', 'B']
fn f(s: Str) -> Int = s.len
print(Str(cs).to_upper(), f(Str(cs)), f(cs)) // <- here
