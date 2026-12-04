// `Pair<V>.last!` names `V` once: asking whether `Pair<V>` walks, and trying a fn of the type
// that does not answer, are readings a later one stands for (resolution.md R1).
fn main(n: Int):
    domain V = 0..n
    var a: [Pair<V>]Int = 0
    a[Pair<V>.last!] = 5
//         ^ resolves domain program.main@0.0#0
    print(a.sum())

main(4)
