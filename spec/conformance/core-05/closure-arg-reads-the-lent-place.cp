// expect: ok, output "3 10 20\n3 10 20"
// rule: 05.10.3
// Capture the length before update lends the map for writing (R10).
var hs: Map<Int, Int> = Map()
for i in 0..4:
    let n = hs.len
    hs.update(i % 3, -1, v => if v < 0: n * 10 else: v + n)
print(hs[0], hs[1], hs[2])
fn local() -> (Int, Int, Int):
    var m: Map<Int, Int> = Map()
    for i in 0..4:
        let n = m.len
        m.update(i % 3, -1, v => if v < 0: n * 10 else: v + n)
    (m[0], m[1], m[2])
let (a, b, c) = local()
print(a, b, c)
