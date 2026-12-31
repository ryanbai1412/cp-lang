// expect: ok, output "11 5\n12 6"
// rule: 04b.1.7
// `s.items.nth(k)` is the item `k` steps in, whatever keys `s` has.
let w = [4, 5, 6].rekey(10..13)
print(w.items.nth(1))
print(w.items.last!)
