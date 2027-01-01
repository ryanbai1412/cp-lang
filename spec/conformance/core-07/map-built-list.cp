// expect: ok, output "15 8"
// input: "3\n"
fn mapped(n: Int) -> Int:
    var total = 0
    for i in 0..n:
        let a = [i, i + 1].map(x => x + i).collect()
        total += a[0] + a[1]
    total

let n = read<Int>()
var xs = [n]
xs.push(n + 1)
let ys = xs.map(x => x + 1).collect()
print(mapped(n), xs[0] + ys[1])
