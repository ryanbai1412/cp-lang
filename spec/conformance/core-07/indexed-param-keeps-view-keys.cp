// expect: ok, output "2 3 3\n0 1 2 3 4 1"
// rule: 07.4.17
fn keys_of<K: Domain>(a: Indexed<K, Int>) -> List<K> = a.keys.collect()
fn first_of<K>(a: Indexed<K, Int>) -> Int = a.first!
let xs = [1, 2, 3, 4, 9]
print(keys_of(xs[2..4]), first_of(xs[2..4]))
print(keys_of(xs), first_of(xs))
