// expect: ok, output "1 5 10 0 0"
// input: "5\n"
// rule: 01.8.8
var calls = 0
fn bound() -> Int:
    calls += 1
    read<Int>()

let xs = [i for i in 0..bound()]
let empty = [i for i in 0..-1]
print(calls, xs.len, xs.sum(), empty.len, [i for i in 0..=2 if i > 2].len)
