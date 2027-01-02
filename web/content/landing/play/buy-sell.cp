// Largest rise between two days. Try 1 2 3.
let n: 1..=8 = read()
let a: [n]1..=9 = read()
var best = 0
for i in 1..n:
    best max= a[i] - a[i - 1]
print(best)

@alt(program)
fn brute():
    let n: Int = read()
    let a: [n]Int = read()
    var gain = 0
    for i in 0..n:
        for j in i + 1..n:
            gain max= a[j] - a[i]
    print(gain)

@gen fn prices():
    let n = gen(1..=8)
    print(n)
    print([n] i => gen(1..=9))
