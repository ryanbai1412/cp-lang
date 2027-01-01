// expect: ok, output "3 2\n4 3 1"
// rule: 02.9.3 07.8.1
// List(xs) copies the positions of the same K that the caller binds as D.
fn make(n: Int) -> (domain K, List<K>):
    domain K = 0..n
    let xs = [n] i => K(i)
    (K, List(xs))

let (domain D, a) = make(3)
let last: D = a[2]
print(D.count, Int(last))

// Inference through Seq must use the local K for both the array and the view.
fn collect_keys(n: Int) -> (domain K, List<K>, List<K>):
    domain K = 0..n
    let xs = [n] i => K(i)
    (K, xs.collect(), xs.map(x => x).collect())

let (domain E, b, c) = collect_keys(4)
let end: E = b[3]
let next: E = c[1]
print(E.count, Int(end), Int(next))
