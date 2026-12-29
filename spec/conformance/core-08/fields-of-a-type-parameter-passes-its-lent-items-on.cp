// expect: ok, output "21\n6"
// rule: 08.2.13
// engines: next
// A walked field keeps its lent items when passed on: `xs.map(..)` holds a lent `List`, and
// walking it or reading its getter calls the method at that lent item.
fn sum<Ss>(..xs: Ss) -> Int where fields(Ss): Seq<Int>:
    var n = 0
    for s in fields(xs):
        for x in s: n += x
    n
fn lens<Ss>(..xs: Ss) -> Int where fields(Ss): Sized:
    var n = 0
    for s in fields(xs): n += s.len
    n
let a = [1, 2, 3]
print(sum(a.map(x => x + 1), a.map(x => x * 2)))
print(lens(a.map(x => x + 1), a.rev))
