use std.rand.{Rng}

// Try n - 1 instead of n + 1 to see a failure.
fn fast(n: Int) -> Int = n * (n + 1) / 2

fn brute(n: Int) -> Int:
    var total = 0
    for i in 1..=n: total += i
    total

// To replay seed 1, change the range to 1..=1.
for seed in 1..=1000:
    var rng = Rng(seed)
    let n = rng.int(1, 30)
    let got = fast(n)
    let want = brute(n)
    if got != want:
        print(seed, n, got, want)
        break
else:
    print("OK")
