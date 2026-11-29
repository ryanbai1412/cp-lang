// expect: ok, output "ok"
// model: first_ge
// model: first_gt
// model: last_le
// model: last_lt
// model: is_empty
// rule: lib.seq
// Sorted lookup on any indexed sequence returns its key: a List and a Str against a scan.
use std.rand.{Rng}

fn opt(x: ?Int) -> Int = if let v = x: v else: -1

var rng = Rng(7)
var bad = ""
for op in 0..300:
    let n = rng.int(0, 6)
    let a = [rng.int(0, 6) for _ in 0..n].sorted()
    let t = rng.int(-1, 7)
    var ge = -1
    var gt = -1
    var le = -1
    var lt = -1
    var txt = ""
    for i in 0..a.len:
        txt = txt + "{Char(97 + a[i])}"
        if ge == -1 and a[i] >= t: ge = i
        if gt == -1 and a[i] > t: gt = i
        if a[i] <= t: le = i
        if a[i] < t: lt = i
    let ch = Char(97 + max(t, 0))
    if opt(a.first_ge(t)) != ge or opt(a.first_gt(t)) != gt or opt(a.last_le(t)) != le or opt(a.last_lt(t)) != lt: bad = "list {a} {t}"
    elif t >= 0 and (opt(txt.first_ge(ch)) != ge or opt(txt.first_gt(ch)) != gt or opt(txt.last_le(ch)) != le or opt(txt.last_lt(ch)) != lt): bad = "str {txt} {ch}"
    elif a.is_empty != (n == 0) or txt.is_empty != (n == 0): bad = "is_empty {a}"
    if bad != "":
        break
print(if bad == "": "ok" else: bad)
