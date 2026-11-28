// expect: ok, output "ok"
// input: "1 300\n"
// model: is_empty
// Against brute force: seeded random lists and tables over runs of 0 to 3 keys, each `is_empty`
// (`Sized`'s default) checked against a count of the elements its walk gives.
use std.rand.{Rng}

let seed = read<Int>()
let n = read<Int>()
var rng = Rng(seed)
var bad = ""
for step in 0..n:
    if bad != "": break
    let m = rng.int(0, 3)
    let xs = [k * 7 for k in 0..m]
    var walked = 0
    for _ in xs: walked += 1
    if xs.is_empty != (walked == 0): bad = "list {step}"
    let a: [0..m]Int = 5
    var cells = 0
    for _ in a: cells += 1
    if a.is_empty != (cells == 0): bad = "table {step}"
print(if bad == "": "ok" else: bad)
