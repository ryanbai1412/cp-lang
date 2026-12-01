// expect: ok, output "2 3"
// rule: R07.9.8
// gap: entries (decision 749) are not implemented yet
let a = [5, 9, 2, 9]
print(a.find(x => x < 5)!.key, a.rfind(x => x > 4)!.key)
