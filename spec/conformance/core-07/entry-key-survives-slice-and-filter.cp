// expect: ok, output "3 0"
// rule: R07.9.10
// gap: entries (decision 749) are not implemented yet
let a = [5, 9, 2, 9]
print(a[2..].max()!.key, a.filter(x => x != 9).max()!.key)
