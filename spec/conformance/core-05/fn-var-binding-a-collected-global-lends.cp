// expect: E0403
// rule: 05.11.1 05.3.8
// A fn sees the type the file body infers for an unannotated global: `roots.collect()` is a List<V>, so `var` binding it in a fn lends it, and writing through that `var` is E0403, not an Unknown let through.
domain V = 0..4
let up: [V]?V = [None, 0, 0, 1]
let forest = Rooted.try_from_parents(up)!
let blocks = forest.roots.collect()
fn grow() -> Int:
    var left = blocks
    left.push(0) // <- here
    left.len
print(grow())
