// expect: E0602
// rule: 05.2.4 05.7.6
fn put<S: IndexedMut<D, T>, D: Domain, T>(mut s: S, i: Int, x: T):
    s[s.keys.nth(i)] = x
var a = [1, 2, 3]
var xs = [a[..2]]
var b = [6, 7, 8]
for w in b.windows(2):
    put(mut xs, 0, w)
b.push(4) // <- here
print(xs[0].first!)
