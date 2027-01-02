// Three brutes in one file. Pick which one Stress compares.
fn triangle(n: Int) -> Int = n * (n + 1) / 2

@alt(triangle)
fn triangle_loop(n: Int) -> Int:
    var sum = 0
    for i in 1..=n: sum += i
    return sum

// Pairs d with n / d, but misses the root of a perfect square.
fn divisors(n: Int) -> Int:
    var count = 0
    var d = 1
    while d * d < n:
        if n % d == 0: count += 2
        d += 1
    return count

@alt(divisors)
fn divisors_slow(n: Int) -> Int:
    var count = 0
    for d in 1..=n:
        if n % d == 0: count += 1
    return count

let n: 1..=30 = read()
print(triangle(n))
print(divisors(n))

@alt(program)
fn brute():
    let n: Int = read()
    var sum = 0
    var count = 0
    for i in 1..=n:
        sum += i
        if n % i == 0: count += 1
    print(sum)
    print(count)
