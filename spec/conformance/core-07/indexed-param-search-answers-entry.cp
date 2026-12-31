// expect: ok, output "1 2\n6"
// rule: R07.5.11
// A read-only `[K]T` parameter is `Keyed<K, T>`, so a search over it answers an entry whose key
// is the source's key, and the entry reads as its value in arithmetic.
fn g<K: Show>(a: [K]Int) = print(a.max()!.key, a.find(x => x < 5)!.key)
fn f<K>(a: [K]Int) -> Int = a.find(x => x > 0)! + a.first!
g([5, 9, 2, 9])
print(f([3, 4]))
