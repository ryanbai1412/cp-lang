// expect: E0603
// rule: 05.6.1 05.7.8
// Returning a list of parameter windows would also return a view of the local clone.
fn keep(a: List<Int>) -> lends List<Slice<List<Int>>>:
    var b = [5, 6, 7]
    let first = b[..2].clone()
    var xs = []
    xs.push(first)
    for w in a.windows(2):
        xs.push(w)
    xs // <- here
let a = [1, 2, 3]
print(keep(a)[0].last!)
