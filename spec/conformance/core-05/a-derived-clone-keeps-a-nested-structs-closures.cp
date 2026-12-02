// expect: ok, output "15 15"
// rule: 05.10.16
// A derived `Clone` of a struct holding a struct with fn fields copies those closures as they
// are: the copy calls the same closures, captures and all.
struct Rg:
    plus: Int -> Int
    var peek: ?(Int -> Int) = None

struct Mt:
    n: Int
    ring: ?Rg = None

fn mk(k: Int) -> Rg:
    var g = Rg(move (a: Int) => a + k)
    g.peek = Some((v: Int) => v * 10)
    g

fn sum(m: Mt) -> Int:
    var n = 0
    if let g = m.ring:
        if let p = g.peek: n += p(1)
        n += g.plus(0)
    n

let m = Mt(1, ring: Some(mk(5)))
print(sum(m), sum(m.clone()))
