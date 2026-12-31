// expect: ok, output "3 2"
// rule: 02.9.3 07.8.1
// List(xs) copies the positions of the same K that the caller binds as D.
fn make(n: Int) -> (domain K, List<K>):
    domain K = 0..n
    let xs = [n] i => K(i)
    (K, List(xs))

let (domain D, a) = make(3)
let last: D = a[2]
print(D.count, Int(last))
