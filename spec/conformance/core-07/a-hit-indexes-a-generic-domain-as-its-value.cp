// expect: ok, output "2 7"
// rule: R06.4.12
// A hit indexes by its value where the key is a generic domain `D`, as where `D` is named:
// `pts[h.last!]` reads the hit `last` answers as the `D` it holds.
fn last_of<D>(pts: [D]Int) -> (Int, Int):
    var h: List<D> = []
    for i in D:
        h.push(i)
    (h.len - 2, pts[h.last!])
domain D = 0..4
let ps: [D]Int = [4, 5, 6, 7]
print(last_of(ps))
