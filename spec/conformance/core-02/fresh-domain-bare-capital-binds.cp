// expect: ok, output "365"
// rule: 02.9.3
// A capitalized name alone first in a tuple `let` binds a fresh domain, as `domain H` does,
// and the other parts are indexed by it.
fn halves(n: Int) -> (domain P, [P]Int):
    domain J = 0..n
    (J, [J] j => j.ord * 2)

fn total() -> Int:
    let (H, twice) = halves(3)
    var s = 0
    for h in H: s += twice[h]
    H.count * 100 + s * 10 + 5
print(total())
