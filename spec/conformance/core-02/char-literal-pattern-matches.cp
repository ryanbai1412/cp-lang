// expect: ok, output "1\n2\n0\n1"
// rule: 02.7.4
// input: "LRxL\n"
// A `Char` literal is a pattern (spec/core/01 `pattern := literal`): `match` on a `Char`, here
// each one of a read `Str`, compares it with the literal.
fn side(c: Char) -> Int = match c:
    'L' => 1
    'R' => 2
    _ => 0
let s: Str = read()
for c in s: print(side(c))
