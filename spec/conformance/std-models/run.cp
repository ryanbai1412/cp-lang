// expect: ok, output "ok"
// input: "5 300\n"
// model: Run
// brute: has_count
// An array over a run of Int keys against a brute List: seeded random low ends (negative too)
// and lengths, comparing len, keys, every read and write, `run.cell`, `run.key` and how the run
// shows, plus `D.has_count` for Int and a declared domain. Reads `seed n`; prints the first
// difference.
use std.rand.{Rng}

domain N = 0..5

let (seed, n): (Int, Int) = read()
var rng = Rng(seed)
var bad = ""
assert not Int.has_count and N.has_count
let full = [N] k => k.ord
if full.len != 5: bad = "len of [N]"
for t in 0..n:
    if bad != "": break
    let lo = rng.int(-20, 20)
    let len = rng.int(0, 8)
    let r = lo..lo + len
    var a = [r] k => k * 3 + 1
    var model = [k * 3 + 1 for k in lo..lo + len]
    let w = rng.int(0, 9)
    if len > 0:
        let k = lo + rng.int(0, len - 1)
        a[k] = w
        model[k - lo] = w
    if a.len != len: bad = "len at {t}"
    if "{a.run}" != "{lo..lo + len}": bad = "show at {t}"
    var c = 0
    for k in a.keys:
        if a[k] != model[c] or a.run.cell(k) != c or a.run.key(c) != k: bad = "key {k} at {t}"
        c += 1
    if c != len: bad = "keys at {t}"
print(if bad == "": "ok" else: bad)
