// expect: ok, output "0 0\n1 1 0"
// rule: 04.2.29 09.3.4
// input: "9223372036854775807 -9223372036854775807\n"
// `x in D` asks, it never traps: an Int far outside a domain that starts below 0 is not in it,
// though its distance from the domain's start is past the largest Int.
domain D = -5..5
let big = read<Int>()
let least = read<Int>()
fn yes(b: Bool) -> Int = if b: 1 else: 0
print(yes(big in D), yes(least in D))
print(yes(-5 in D), yes(4 in D), yes(5 in D))
