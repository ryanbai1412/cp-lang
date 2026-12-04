let (n, m): (1..=9, 2..=100) = read()
domain V = 0..n
domain E = (u: ‸1V, v: V)
domain P = (‸2V, V)
fn g(p: 2..=100) -> Int:
    type ‸3W = Mod(p)
    let w: ‸4W = W(3)
    domain ‸5F = (V, ‸6V)
    let f: ‸7F = (V(0), V(0))
    (w * w).v + Int(f.0)
let e: ‸8E = (u: V(0), v: V(0))
let q: ‸9P = (V(0), V(0))
print(g(m), Int(e.u), Int(q.1))
// A type a fn body makes, `type W = Mod(p)`'s or a product domain's, is named by its binder
// there, and each domain a product writes names that domain (R03.5.1, R04.2.10).
// expect 1: domain V = 0..n
// expect 2: domain V = 0..n
// expect 3: type W = Mod(p)
// expect 4: type W = Mod(p)
// expect 5: domain F = (V, V)
// expect 6: domain V = 0..n
// expect 7: domain F = (V, V)
// expect 8: domain E = (u: V, v: V)
// expect 9: domain P = (V, V)
// expect-diags: none
