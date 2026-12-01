// expect: ok, output "1 2 1"
// rule: R07.9.14
// gap: entries (decision 749) are not implemented yet
let a = [3, 1, 1]
print(a.items.min()!.key, a.min(ties: Ties.Last)!.key, a.items.sorted()[0].key)
