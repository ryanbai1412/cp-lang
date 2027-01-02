fn fast(n: Int) -> Int = n * (n + 1) / 2

@alt(fast)
fn brute(n: Int) -> Int:
    var ans = 0
    for i in 1..=n: ans += i
    return ans

let n: 1..=20 = read()
print(fast(n))
