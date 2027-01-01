// expect: ok, output "252"
// rule: 05.9.2
// input: "8\n"
let n = read<Int>()
var xs: List<Int> = []
for i in 0..n: xs.push(n - i)
xs.sort()
fn pairs() -> yields Int:
    for (a, b) in xs.adjacent: yield a + b
var total = 0
for k in 0..4:
    for x in pairs(): total += x
print(total)
