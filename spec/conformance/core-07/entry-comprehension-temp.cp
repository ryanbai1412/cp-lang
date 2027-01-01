// expect: ok, output "4"
// rule: R07.9.11
let n = 3
let best = if n == 0: None else: max(i * i for i in 0..n)
print(best!.val)
