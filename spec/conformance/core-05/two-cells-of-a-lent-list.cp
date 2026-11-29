// expect: ok, output "4 13"
// rule: 05.8.2
// Two literal cells of a lent list are apart, inside a fn that has the list lent.
fn g(mut a: List<Int>):
    let p = mut a[0]
    let q = mut a[2]
    p += q
    q += 10
var a = [1, 2, 3]
g(mut a)
print(a[0], a[2])
