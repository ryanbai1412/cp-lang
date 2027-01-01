// expect: ok, output "7\n4 4"
// rule: 05.2.4 05.7.6
fn put<S: IndexedMut<D, T>, D: Domain, T, U>(mut s: S, x: T, unused: U):
    s[s.keys.nth(0)] = x
var a = [1, 2, 3]
var xs = [a[..2]]
var b = [6, 7, 8]
var c = [9, 10, 11]
for w in b.windows(2):
    put(mut xs, w, c[..2])
c.push(4)
print(xs[0].first!)
b.push(4)
print(b.len, c.len)
