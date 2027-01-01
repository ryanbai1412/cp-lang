fn kernel(n: Int, reps: Int, a: List<Int>) -> Int:
    let p = 998244353
    var acc = 1
    for r in 0..reps:
        let shift = (r + 1) % p
        for i in 0..n:
            var v = acc * 31 % p + a[i] % p
            if v >= p: v -= p
            v += shift
            if v >= p: v -= p
            acc = v
    acc

let n: Int = read()
let reps: Int = read()
let a: [0..n]Int = read()
print(kernel(n, reps, a))
