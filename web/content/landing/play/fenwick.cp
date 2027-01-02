// Point additions and inclusive prefix sums. Each line is (index, delta, query).
domain I = 0..8
let q: Int = read()
var tree = Fenwick<I, Int>()
for _ in 0..q:
    let i: I = read()
    let delta: Int = read()
    let end: I = read()
    tree.add(i, delta)
    print(tree.prefix(end.r))

@alt(program)
fn scan():
    let q: Int = read()
    var a: [I]Int = [I] i => 0
    for _ in 0..q:
        let i: I = read()
        let delta: Int = read()
        let end: I = read()
        a[i] += delta
        var total = 0
        for j in I:
            if j <= end: total += a[j]
        print(total)

@gen fn operations():
    let q = gen(1..=20)
    print(q)
    for _ in 0..q:
        print(gen(0..=7), gen(-9..=9), gen(0..=7))
