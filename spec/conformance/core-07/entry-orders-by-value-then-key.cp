// expect: ok, output "1 2 1"
// rule: R07.9.14
// Entries order by value, then key: the smaller of two equal values is the one further left.
let a = [3, 1, 1]
let es: List<Entry<Int, Int>> = [a.max()!, a.min(ties: Ties.Last)!, a.min()!]
print(a.min()!.key, a.min(ties: Ties.Last)!.key, es.sorted()[0].key)
