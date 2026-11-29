// expect: ok, output "ok"
// input: "1 300\n"
// model: sums
// model: multiplies
// model: extreme
use std.rand.{Rng}
use std.algebra.{Extreme, FromOp, Monoid}

fn sum_mul<M: FromOp<Int>>(op: M) -> (Bool, Bool) = (op.sums(), op.multiplies())
fn keeps<M: FromOp<Int>>(op: M) -> ?Extreme = op.extreme()
fn folded<M: FromOp<Int>>(op: M, xs: List<Int>) -> Int:
    let m = op.monoid()
    var acc = m.id
    for x in xs: acc = m.op(acc, x)
    acc

let seed = read<Int>()
let n = read<Int>()
var rng = Rng(seed)
var bad = ""
let mine = Monoid<Int>(0, (a, b) => a + b)
if sum_mul(+) != (true, false) or keeps(+) != None: bad = "`+` names itself wrong"
if sum_mul(*) != (false, true) or keeps(*) != None: bad = "`*` names itself wrong"
if sum_mul(max) != (false, false) or keeps(max) != Some(Extreme.Max): bad = "`max` names itself wrong"
if sum_mul(min) != (false, false) or keeps(min) != Some(Extreme.Min): bad = "`min` names itself wrong"
if sum_mul(mine) != (false, false) or keeps(mine) != None: bad = "a Monoid of your own names an op"
for k in 0..n:
    if bad != "": break
    let xs = [rng.int(-9, 9) for _ in 0..rng.int(0, 6)]
    var s = 0
    var p = 1
    var hi = Int.MIN
    var lo = Int.MAX
    for x in xs:
        s += x
        p *= x
        hi = max(hi, x)
        lo = min(lo, x)
    if folded(+, xs) != s or folded(mine, xs) != s: bad = "op {k}: `+` over {xs}"
    elif folded(*, xs) != p: bad = "op {k}: `*` over {xs}"
    elif folded(max, xs) != hi or folded(min, xs) != lo: bad = "op {k}: min/max over {xs}"
print(if bad == "": "ok" else: bad)
