// expect: ok, output "28"
// rule: 05.3.5 07.12.5
// input: "8\n"
// cf2285E: search the indexed receiver in place on every call.
let n = read<Int>()
let cand: List<List<Int>> = [List(0..n), List(1..=n)]
var total = 0
for q in 0..n:
    total += Int(cand[q % 2].bsearch(x => x >= q + q % 2))
print(total)
