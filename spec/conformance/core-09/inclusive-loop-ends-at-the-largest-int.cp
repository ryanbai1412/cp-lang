// expect: ok, output "3 9223372036854775807\n1\n0"
// rule: 09.3.4
// `lo..=hi` stops at `hi` with no step past it, so a loop through the largest Int ends there with
// no overflow; an empty or one-value range runs its body that many times.
let top = 9223372036854775807
var c = 0
var last = 0
for i in top - 2..=top:
    c += 1
    last = i
print(c, last)
var one = 0
for i in 5..=5: one += 1
print(one)
var none = 0
for i in 3..=2: none += 1
print(none)
