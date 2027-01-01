// expect: ok, output "2 5"
// rule: 10.2.3
// input: "7 2 5\n"
// Input.position returns the value of D.at through an optional scalar.
let n: 1..=500000 = read()
let ends = read<Range<1..=n>>()
print(ends.first!, ends.last!)
