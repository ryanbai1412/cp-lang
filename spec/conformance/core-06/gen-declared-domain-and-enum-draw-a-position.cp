// expect: ok, output "YES YES YES 3 2 YES"
// rule: 06.4.3
// A declared domain, an enum without payloads, a domain in a body and a range type each draw a
// position, `D.nth(rand(0, D.count - 1))`, through the `Random` row registered beside `Domain`.
enum Color = Red | Green | Blue
domain V = 0..5
domain One = 3..4
fn inner() -> Int:
    domain W = 0..4
    gen<W>().ord
let c = gen<Color>()
let v: V = gen()
let o = gen<One>()
print(yes(c.ord < 3), yes(v.ord < 5), yes(inner() < 4), o.ord + 3, gen<2..=2>(), yes(o.ord == 0))
