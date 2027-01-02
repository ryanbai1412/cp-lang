// expect: ok, output "3 3"
// rule: 08.2.14
// The stored key identifies V in either spelling of the generic parameter.
struct G<V>(data: [V]Int)
fn implicit(g: G<V>) -> Int = V.count
fn explicit<V>(g: G<V>) -> Int = V.count
domain P = 0..3
let g = G<P>([P] p => p.ord)
print(implicit(g), explicit(g))
