// expect: ok, output "28"
// input: "4\n"
// Each turn constructs two independent buffers. Unpacking needs neither snapshot.
fn pair(n: Int) -> Int:
    var total = 0
    for i in 0..n:
        let (a, b) = (List.filled(n, i), List.filled(n, n + i))
        total += a[i] + b[i]
    total

print(pair(read<Int>()))
