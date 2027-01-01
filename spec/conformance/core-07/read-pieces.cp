// expect: ok, output "6 4"
// input: "3\n"
// Distinct runs and empty pieces each put a yield inside the hot loop.
let n = read<Int>()
let values = List(0..n)
var total = 0
for run in values.runs(): total += run.first! + run.len
let zeros = [0 for i in 0..n]
var count = 0
for part in zeros.split(0): count += 1 + part.len
print(total, count)
