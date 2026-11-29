// expect: ok, output "2 3"
// rule: 10.2.3
// input: "2 3\n"
// A record's derived `Read` reads a field of a top-level domain through the domain's own impls.
domain V = 1..=5
struct S(v: V, x: Int)
let s = read<S>()
print(Int(s.v), s.x)
