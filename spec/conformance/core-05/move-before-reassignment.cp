// expect: ok, output "4 0 3 6"
// input: "3\n"
// rule: 05.5.3
// The next loop iteration reads a new value of row. Cleanup before
// the assignment must not keep the previous buffer live at the push.
fn rows(var row: List<Int>, n: Int) -> List<List<Int>>:
    var out: List<List<Int>> = []
    for i in 1..=n:
        let next = List<Int>.filled(n, i)
        out.push(row)
        row = next
    out.push(row)
    out

let n: Int = read()
let saved = rows(List<Int>.filled(n, 0), n)
var total = 0
for row in saved: total += row[0]
print(saved.len, saved[0][0], saved[n][0], total)
