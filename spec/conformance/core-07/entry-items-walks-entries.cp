// expect: ok, output "0 7\n1 8\n0 7"
// rule: R07.9.7
// gap: entries (decision 749) are not implemented yet
let a = [7, 8]
for (i, x) in a.items: print(i, x)
let e = a.items.first!
print(e.key, e.val)
