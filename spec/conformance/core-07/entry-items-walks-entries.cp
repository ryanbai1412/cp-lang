// expect: ok, output "0 7\n1 8\n1 8"
// rule: R07.9.7
// `items` walks `(key, x)` pairs; a search answers an entry, its key `.key` (decision 805).
let a = [7, 8]
for (i, x) in a.items: print(i, x)
let e = a.find(x => x > 7)!
print(e.key, e.val)
