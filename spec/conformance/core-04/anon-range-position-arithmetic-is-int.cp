// expect: ok, output "107\n207\n307\nYES"
// rule: 04.4.30
let n = 3
let a: [1..=n]Int = 7
for (k, x) in a.items: print(k * 100 + x)
for (k, _) in a.items:
    if k % 3 == 0 and k * k == 9: print("YES")
