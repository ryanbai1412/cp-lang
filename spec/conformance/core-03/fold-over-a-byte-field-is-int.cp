// expect: ok, output "600 200 200"
// rule: 03.1.7
// A fold over a byte-wide field sums in `Int`; `max` keeps the element type, its range.
domain D = 0..3
struct G:
    w: [D]0..=255
let g = G([200, 200, 200])
print(g.w.fold(+), g.w.fold(max), g.w.fold(|))
