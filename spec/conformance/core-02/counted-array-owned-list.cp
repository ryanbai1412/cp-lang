// expect: ok, output "4 13"
// input: "3\n"
// rule: 02.8.2
// An owning parameter takes the buffer. Its list can append after the last cell.
fn extend(var xs: List<Int>):
    xs.push(10)
    print(xs.len, xs.sum())
let n = read<Int>()
let a: [0..n]Int = [0..n] i => i
extend(a)
