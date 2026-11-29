// expect: ok, output "ok"
// input: "1 300\n"
// model: wrapping_add
// `a.wrapping_add(b)` against the `I128` sum taken mod 2^64 into Int's width, for ends near
// `Int.MAX`, `Int.MIN` and 0; a sum that lands on -2^63, which no `Int` is, is skipped.
use std.rand.{Rng}
let seed = read<Int>()
let n = read<Int>()
var rng = Rng(seed)
let two63 = I128(Int.MAX) + I128(1)
fn pick(mut rng: Rng) -> Int:
    let k = rng.int(0, 9)
    match rng.int(0, 2):
        0 => Int.MAX - k
        1 => Int.MIN + k
        _ => k - 5
var bad = ""
for i in 0..n:
    let (a, b) = (pick(mut rng), pick(mut rng))
    var r = I128(a) + I128(b)
    if r >= two63: r -= two63 * I128(2)
    if r < -two63: r += two63 * I128(2)
    if r != -two63 and bad == "" and Int(r) != a.wrapping_add(b):
        bad = "op {i}: {a}.wrapping_add({b}) = {a.wrapping_add(b)}, want {r}"
print(if bad == "": "ok" else: bad)
