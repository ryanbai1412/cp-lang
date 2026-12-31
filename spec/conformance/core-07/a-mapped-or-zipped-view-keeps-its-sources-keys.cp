// expect: ok, output "1 2 1\n1 0\n2 1"
// rule: R07.9.8
// A view that remakes each element keeps the source's keys (decision 813): `a.map(f)` and
// `zip(a, b)` answer hits whose `.key` is `a`'s and that read as the remade element, in
// generic code too.
fn top<S: Indexed<K, T>, K: Domain, T: Ord>(s: S) -> K = s.max()!.key.clone()
let a = [5, 9, 2]
let m = a.map(x => x * 2)
print(m.max()!.key, m.last!.key, top(m))
print(zip(a, [1, 0, 7]).find(p => p._1 == 0)!.key, a.items.min()!.key)
print(m.rev.min()!.key, m.max()! / 18)
