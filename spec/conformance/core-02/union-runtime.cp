// expect: ok, output "5 0 4 10 6"
// rule: 02.9.6
// input: "3\n"
let n: 1..=8 = read()
domain A = 4..6
domain B = 1..=n
domain Empty = 0..0
domain C = A + (Empty + B)
domain D = A.count + n + 1
let a = [C] i => i.ord
print(C.count, a[C.first!], a[C.last!], a.sum(), D.count)
