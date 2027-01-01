// expect: ok, output "0 2 6 3 9"
// input: "3\n"
// A whole item can move into a new owner. Unpacking it for reads should
// keep both buffers in the callback until the end of the turn.
fn pairs(n: Int) -> yields (List<Int>, List<Int>):
    for i in 0..n: yield ([i], [i + 1])

let n: Int = read()
var src: List<List<Int>> = []
for i in 0..n: src.push([i])
var dst: List<List<Int>> = []
var total = 0
for row in src.drain():
    for _ in 0..2: total += row[0]
    if row[0] == 0: continue
    dst.push(row)
var saved = 0
for row in dst: saved += row[0]
var unpacked = 0
for (a, b) in pairs(n): unpacked += a[0] + b[0]
print(src.len, dst.len, total, saved, unpacked)
