// expect: ok, output "1 2 0\n2"
// rule: 07.5.11 08.1.1
// A read-only `[K]T` parameter's `clone()` is the array's: `Clone for D` needs `D: Domain`, which
// the parameter's template does not meet, so the body reads it as the array.
domain Pos = 0..3
fn cl(a: [Pos]Pos) -> [Pos]Pos = a.clone()
let b = cl([Pos] p => Pos((Int(p) + 1) % 3))
print(b[Pos(0)].ord, b[Pos(1)].ord, b[Pos(2)].ord)
fn first_kept(a: [Pos]Int) -> Int:
    let c = a.clone()
    c[Pos(0)]
print(first_kept([Pos] p => Int(p) + 2))
