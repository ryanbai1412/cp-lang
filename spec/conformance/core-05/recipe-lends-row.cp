// expect: ok, output "65"
// rule: 05.9.2 07.6.2
// input: "8\n"
// A held walk yields the same storage on every turn. Neither the forwarding
// closure nor its consumer owns the row. Read it again after both walks.
fn repeats(row: List<Int>, n: Int) -> yields lends List<Int>:
    for _ in 0..n: yield row

fn total(row: List<Int>) -> Int:
    let walk = repeats(row, row.len)
    var size = 0
    for xs in walk: size += xs.len
    for xs in walk: size += xs[0]
    size + row[1]

let n = read<Int>()
let row = List(0..n)
print(total(row))
