// expect: ok, output "YES"
// rule: std.heap.MeldHeaps.meld
// Each new minimum puts the old heap on the left. Pushing its successor swings
// that heap to the right. The two right spines interleave for 19,999 merge steps.
use std.heap.{Meld, MeldHeaps}
let n = 20_000
var p = MeldHeaps<Int>()
var a = Meld<Int>()
var b = Meld<Int>()
for i in 0..(n / 2):
    let x = n - 2 * (i + 1)
    p.push(mut a, x)
    p.push(mut a, x + 1)
    p.push(mut b, x + 1)
    p.push(mut b, x + 2)
var both = p.meld(a, b)
let got = p.drain(mut both)
// Zero and n occur once each, with two copies of every value in between.
let want = [(i + 1) / 2 for i in 0..(2 * n)]
print(yes(got == want))
