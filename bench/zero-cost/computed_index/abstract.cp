// A generic read with a computed key before an update of the same row.
fn scan<S: IndexedMut<K, Int>, K: Domain>(mut a: S):
    let ks = a.keys
    for i in 1..a.len:
        a[ks.nth(i)] += a[ks.nth(i - 1)]

let n: Int = read()
var a = List.filled(n, 1)
scan(mut a)
print(a[n - 1])
