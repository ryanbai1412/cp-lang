// A probe, and a trial its caller discards, record no name facts (check.md K0.5): each name
// they check resolves once, as the check that stands resolves it, and a trial kept keeps its
// facts.
fn main(n: Int):
    var rows: List<List<Int>> = [[], []]
    // A lent receiver: its check as a value is discarded, and it is checked again as a place.
    rows[0].push(n)
//  ^^^^ resolves local rows
//               ^ resolves param n
    // A receiver read as a value keeps that check.
    var xs: List<Int> = [n]
    print(xs.len)
//        ^^ resolves local xs
    // A counted domain keeps the check of its count.
    domain D = n
//             ^ resolves param n
    // A probed place: its type is read, then the fill checks it.
    var best: Map<Int, Int> = Map()
    best[n] ??= n
//  ^^^^ resolves local best
//       ^ resolves param n
//              ^ resolves param n
    xs[0] += n
//  ^^ resolves local xs
//           ^ resolves param n

main(3)
