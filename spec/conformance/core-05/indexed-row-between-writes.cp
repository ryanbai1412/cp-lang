// expect: ok, output "56 1\n12 2"
// rule: 05.3.5 07.12.5 10.1.1
// input: "2\n8\n4\n"
// As in CF2285E, a row lives through the inner search loop.
// The outer loop replaces it before the next round.
var cases = 0
@!multitest
cases += 1
let n = read<Int>()
var rows: List<List<Int>> = [[]]
var total = 0
for round in 0..2:
    rows[0] = List(round..n + round)
    for q in 0..n:
        let cut = Int(rows[0].bsearch(x => x >= q + round))
        if cut < rows[0].len:
            total += rows[0][cut] - round
print(total, cases)
