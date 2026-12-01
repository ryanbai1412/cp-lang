// expect: ok, output "4 9"
// rule: 07.5.11
// A fn with a `[K]T` parameter passed as a fn value: each call through it fills the template.
domain V = 0..2
fn pick(comp: [V]Int) -> Int = comp[V(0)]
fn sum_of<K>(xs: [K]Int) -> Int = xs.sum()
fn apply(f: ([V]Int) -> Int, a: [V]Int) -> Int = f(a)
let a: [V]Int = [4, 5]
print(apply(pick, a), apply(sum_of, a))
