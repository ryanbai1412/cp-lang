// expect: ok, output "0 4 YES\n"
// rule: 02.9.3 02.9.2
// A result's `_` the body fills with a domain it declares is the result's own fresh domain, even where the struct holds it only as values: each call's binding owns it.
pub struct Lp<V, L: Ordered>:
    pub pos: [V]L
fn mk<V: Domain>(n: Int, early: Bool) -> Lp<V, _>:
    domain Slot = 0..n
    if early:
        return Lp<V, Slot>([V] v => Slot.nth(n - 1))
    Lp<V, Slot>([V] v => Slot.nth(Int(v) % n))
domain V = 0..3
let a = mk<V>(2, false)
let b = mk<V>(5, true)
print(Int(a.pos[V(2)]), Int(b.pos[V(0)]), yes(a.pos[V(0)] < a.pos[V(1)]))
