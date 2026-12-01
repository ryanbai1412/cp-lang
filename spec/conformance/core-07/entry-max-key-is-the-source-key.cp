// expect: ok, output "9 1\n3"
// rule: R07.9.7 R07.9.8
// gap: entries (decision 749) are not implemented yet
let a = [5, 9, 2, 9]
print(a.max()!, a.max()!.key)
print(a.max(ties: Ties.Last)!.key)
