// expect: ok, output "2\nyes"
// rule: 05.5.3
// A param read in a loop is read again each round, so the struct built from it before the loop
// takes a copy, not its last read: the C++ moved `before` out and the loop called an empty fn.
struct Q:
    f: (Int, Int) -> Bool
    xs: List<Int>

fn mk(var before: (Int, Int) -> Bool = (x, y) => x < y) -> Q:
    var q = Q(before, [3, 1, 2])
    var c = 0
    for i in 0..3:
        while c < 2 and before(q.xs[i], 2):
            c += 1
    print(c)
    q

let q = mk()
print(if q.f(1, 2): "yes" else: "no")
