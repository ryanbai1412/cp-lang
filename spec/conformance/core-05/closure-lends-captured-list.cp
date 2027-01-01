// expect: ok, output "4"
// rule: 05.3.5 13.3.2
// input: "8\n"
// Each forwarded predicate borrows the same list. Half the searches hit.
fn hits(xs: List<Int>) -> Int:
    let s = SortedSet.of([xs.len / 2 - 1])
    var total = 0
    for i in 0..xs.len:
        if s.first_true(x => x >= xs[i]) != None: total += 1
    total
let n = read<Int>()
print(hits(List(0..n)))
