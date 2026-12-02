// expect: E0602
// rule: 05.3.5
// `old` lends the field (R05.3.5), so pushing to it while `old` is used after is an error.
struct S:
    var ks: List<Int>
fn grow(mut s: S):
    let old = s.ks
    for i in 0..2: s.ks.push(i) // <- here
    s.ks = [old.len]
    print(old)
var s = S(ks: [1, 2])
grow(mut s)
print(s.ks)
