// expect: E0302
// rule: 02.9.3
// Forwarding a held tuple must preserve the link between the key and its payload.
fn wrong() -> (domain C, Compressed<C, Int>):
    let (domain A, x) = compress([1, 2, 3])
    let (domain B, y) = compress([7])
    let pair = (A, y)
    pair // <- here
let (domain D, z) = wrong()
print(D.count, z.len)
