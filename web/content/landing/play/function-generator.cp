// Count unordered pairs. Both alternatives see the same generated n.
fn pairs(n: Int) -> Int = n * (n - 1) / 2

@alt(pairs)
fn enumerate_pairs(n: Int) -> Int:
    var count = 0
    for i in 0..n:
        for j in i + 1..n: count += 1
    return count

let n: Int = read()
print(pairs(n))

@alt(program)
fn solve_slow():
    let n: Int = read()
    var count = 0
    for i in 0..n: count += i
    print(count)

@gen fn input():
    print(gen(0..=20))
