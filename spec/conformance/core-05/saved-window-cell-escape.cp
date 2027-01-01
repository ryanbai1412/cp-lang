// expect: E0603
// rule: 05.7.9
fn store(mut xs: List<Slice<List<Int>>>):
    var b = [6, 7, 8]
    for w in b.windows(2):
        xs[0] = w // <- here
var a = [1, 2, 3]
var xs = [a[..2]]
store(mut xs)
print(xs[0].first!)
