// expect: ok, output "7 7 7 0 YES"
// rule: 06.4.3
// A record that writes its own `impl Random` draws through it, not the field-by-field derive
// (decision 709); a derived record holding one draws that field through the written impl too.
struct Pt(x: 0..=9, y: 0..=9)
impl Random for Pt:
    fn gen() -> Pt = Pt(7, 7)
struct Pair(a: Pt, b: 0..=0)
struct Free(x: 0..=9)
let p = gen<Pt>()
let q = gen<Pair>()
print(p.x, p.y, q.a.x, q.b, yes(gen<Free>().x <= 9))
