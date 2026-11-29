// expect: ok, output "ok"
// input: "1 300\n"
// model: WideRange
// model: piece
// `T.span(lo, hi, through, by)` on `U64` and `I128` ends near their least and greatest values
// against the values `lo + i * by` counted on `I128`, and `V.piece(lo, hi)` against the
// positions `lo` to `hi - 1`.
use std.rand.{Rng}
use std.ranges.{Discrete}
let seed = read<Int>()
let n = read<Int>()
var rng = Rng(seed)
domain V = 0..20
fn mk<T: Discrete>(lo: T, hi: T, through: Bool, by: Int) -> T.Range = T.span(lo, hi, through, by)
fn want(lo: I128, hi: I128, through: Bool, by: Int) -> List<Str>:
    let end = if through: hi else: hi - I128(1)
    if end < lo: return []
    [(lo + I128(i) * I128(by)).show() for i in 0..=Int((end - lo) / I128(by))]
let itop = (I128(1) << 126) - I128(1) + (I128(1) << 126)
let utop = (I128(1) << 64) - I128(1)
var bad = ""
for i in 0..n:
    let through = rng.int(0, 1) == 1
    let by = rng.int(1, 4)
    let (a, b) = (rng.int(0, 12), rng.int(0, 12))
    let (got, w) = match rng.int(0, 4):
        0 => ([x.show() for x in mk(itop - I128(a), itop - I128(b), through, by)],
              want(itop - I128(a), itop - I128(b), through, by))
        1 => ([x.show() for x in mk(-itop + I128(a), -itop + I128(b), through, by)],
              want(-itop + I128(a), -itop + I128(b), through, by))
        2 => ([x.show() for x in mk(U64(-1 - a), U64(-1 - b), through, by)],
              want(utop - I128(a), utop - I128(b), through, by))
        3 => ([x.show() for x in mk(U64(a), U64(b), through, by)],
              want(I128(a), I128(b), through, by))
        _ => ([Int(v).show() for v in V.piece(a, b + 8)],
              [k.show() for k in a..b + 8])
    if bad == "" and got != w: bad = "op {i}: {got}, want {w}"
print(if bad == "": "ok" else: bad)
