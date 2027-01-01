// expect: ok, output "32"
// rule: 05.3.5
// input: "8\n"
// Unpacking each entry borrows its list for the body of the loop.
let n = read<Int>()
let at = (0..n).group(by: i => i % 2)
var total = 0
for _ in 0..n:
    for (k, v) in at: total += k * v.len
print(total)
