// expect: ok, output "2000000000\nYES YES NO"
// rule: 03.1.7
// A tree total over `w: 1..=1e9` is held in the weight type's `Summand.Sum`, an `Int`, so two
// heaviest edges add past the range (corpus ccc17s4).
domain V = 0..3
domain E = 0..3
let es: [E](u: V, v: V, w: 1..=1e9) = [(u: V(0), v: V(1), w: 1e9), (u: V(1), v: V(2), w: 1e9), (u: V(0), v: V(2), w: 1e9)]
let (total, take) = kruskal(es)
print(total)
print(yes(take[E(0)]), yes(take[E(1)]), yes(take[E(2)]))
