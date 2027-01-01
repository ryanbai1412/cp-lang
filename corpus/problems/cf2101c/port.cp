// Source: Codeforces 2101C, 23 Kingdom, https://codeforces.com/contest/2101/problem/C
// limits: 4000 ms, 250 MB
// Problem: multitest, sum n <= 2e5, a_i in 1..=n. Choose b_i in 1..=a_i to maximize the
//   beauty: the sum over distinct values v in b of (last index of v - first index of v).
// Solution: give the earliest indices the largest still-free value <= a[i]; the t-th index
//   that gets one is the best t-th left end. The free value is the label of a[i]'s set in a DSU
//   (0 = none left), and taking it joins its set to the one below. The same scan from the
//   right gives the right ends. Pair the t-th left with the t-th right and add the spans while
//   positive. O(n α(n)).
// Bounds: n: 1..=200_000; a: 1..=n

@!multitest
let n: 1..=200_000 = read()
domain Value = 1..=n
let a: [0..n]Value = read()
domain V = 0..=n

fn reflect(i: Int) -> Int = n - 1 - i

fn greedy_picks(xs: [0..n]Value) -> List<Int>:
    // the largest free value <= v is the label of v's set; 0 means none
    var free = DsuOf<V, Int>(init: v => v.ord, join: min)
    var picks: List<Int> = []
    for (i, x) in xs.items:
        let v = free.get(V(x.ord + 1))
        if v > 0:
            free.unite(V(v - 1), V(x.ord + 1))
            picks.push(i)
    picks

let left = greedy_picks(a)
let right_rev = greedy_picks([0..n] i => a[reflect(i)])
let ans = sum(max(0, reflect(r) - l) for (l, r) in zip(left, right_rev))
print(ans)
