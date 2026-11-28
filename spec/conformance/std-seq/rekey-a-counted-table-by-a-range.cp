// expect: ok, output "10 30\n5 10\n6 20\n7 30"
// rule: 04b.1.5
domain V = 1..=3
let x = [V] v => Int(v) * 10
let t = x.rekey(5..8)
print(t[5], t[7])
for (k, v) in t.items: print(k, v)
