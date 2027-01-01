// expect: ok, output "8 7 2\n2\n7 8"
// rule: 02.6.2 06.4.16
// The local A indexes all eight masks of K, not the two masks of Outer.
domain Outer = 0..1
type A = Outer.subsets

fn probe<K: Domain>(i: K):
    type A = K.subsets
    var dp = [A]0
    dp[Subset<K>.single(i)] = 7
    print(dp.len, dp[A.single(i)], Outer.subsets.count)

    type Mask = K.subsets
    let rows = [K] j =>
        var row = [Mask]0
        row[Mask.single(j)] = 7
        row
    if true:
        type Mask = Outer.subsets
        print(Mask.count)
    print(rows[i][Mask.single(i)], Mask.count)

domain Bits = 0..3
probe(Bits(2))
