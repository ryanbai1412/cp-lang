// expect: ok, output "0"
// rule: 08.1.9
// A bare `+` wanted as a SegTree's op is its own fn item, which meets the `Op` bound through
// the ordinary impl lookup, so it folds `Int` with identity `0`, not `?Int`.
domain E = 0..0
let s = SegTree<E, Int>(+)
print(s.all)
