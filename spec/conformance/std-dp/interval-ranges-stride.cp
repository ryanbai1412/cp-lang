// expect: ok, output "1 4 3\n2 3 1\n1 2 2 4\n1 3 3 4"
// A dense walk names the same interval in either direction. A stepped
// singleton has no gaps. Both halves of each split are valid keys.
domain V = 10..15
fn show(r: V.ranges):
    print(r.l.ord, r.r.ord, r.len)
let whole: V.ranges = (V(11)..=V(13)).rev
show(whole)
show((V(12)..=V(13)).step(3))
for (a, b) in whole.splits:
    let x: V.ranges = a
    let y: V.ranges = b
    print(x.l.ord, x.r.ord, y.l.ord, y.r.ord)
