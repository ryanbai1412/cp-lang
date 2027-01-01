// expect: ok, output "24"
// rule: 05.3.5 07.1.3
// input: "8\n"
// Starting a walk and taking just its first item costs constant time,
// even when another round replaces the row.
let n = read<Int>()
var rows: List<List<Int>> = [[]]
var total = 0
for start in 1..=2:
    rows[0] = List(start..n + start)
    for _ in 0..n:
        for x in rows[0]:
            total += x
            break
print(total)
