// expect: ok, output "YES NO NO NO NO YES YES NO\n0 q q z\n98 7 3\n"
// rule: 01.9.1
// A struct a fn body declares is its block's: it derives `==` and `<` like a top-level one, hides a top-level struct of its name, and another fn's struct of the same name is another struct.
struct P(a: Int)
fn f() -> Int:
    struct P(a: Int, b: Char)
    let xs = [P(1, 'z'), P(1, 'a'), P(0, 'q')]
    let m = xs.min() ?? P(9, 'x')
    print(yes(xs[1] == xs[1]), yes(xs[1] < xs[1]), yes(xs[0] == xs[1]), yes(xs[0] < xs[1]),
        yes(xs[2] == xs[1]), yes(xs[2] < xs[1]), yes(P(1, 'a') == xs[1]), yes(P(1, 'a') < xs[1]))
    print(m, m.b, (xs.max() ?? m).b)
    let p = xs[1]
    p.a + Int(p.b)
fn g() -> Int:
    struct P(c: Int)
    P(7).c
print(f(), g(), P(3).a)
