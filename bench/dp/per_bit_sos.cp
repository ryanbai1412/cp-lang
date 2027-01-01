use std.rand.Rng

@!multitest

fn fast<K: Domain + Show>(arr: List<(K.subsets, K.subsets)>) -> Int:
    let n = arr.len
    let k = K.len

    let arr = arr.map((a, b) =>
        if [a, b].contains(a & b):
            return (a & b, a & b)
        return (a, b)
    )

    let cnt = [K] i =>
        var narr = [K.subsets]0
        for (a, b) in arr:
            if i in a:
                narr[a.complement()] += 1
            if i in b:
                narr[b.complement()] += 1
            if i in a or i in b:
                narr[a.complement() & b.complement()] -= 1

        sos(mut narr, Sup)
        narr

    var dp = [K.subsets]0

    for x in K.subsets:
        if x.is_empty:
            continue

        var ans = 0
        for i in x:
            let nxt = x - Subset<K>.single(i)
            ans max= cnt[i][nxt] * (x.len - 1) + dp[nxt]

        dp[x] = ans

    let ans = dp[Subset<K>.full] + arr.count(a => a.0 == Subset<K>.empty) * k

    return n * k - ans

fn slow<K: Domain>(arr: List<(K.subsets, K.subsets)>) -> Int:
    let n = arr.len
    let k = K.len
    let (domain I, arr) = arr.with_domain()

    var ans = 0

    for ord in arr.permutations():
        for mask in I.subsets:
            var cans = 0
            var cv = Subset<K>.empty

            for i in I:
                if i in mask:
                    cv |= ord[i.ord].0
                else:
                    cv |= ord[i.ord].1

                cans += cv.complement().len
            ans max= cans

    n * k - ans

fn gener(mut rand: Rng) -> (domain K, List<(K.subsets, K.subsets)>):
    let n = rand.int(1, 5)
    let k = rand.int(1, 5)

    domain K = [k]
    type A = K.subsets

    let arr = [n] i => (A(U64(rand.int(0, Int(A.full)))), A(U64(rand.int(0, Int(A.full)))))
    (K, arr)

fn stress():
    var rand = Rng(1412)

    while true:
        let (domain K, arr) = gener(mut rand)
        let a = fast(arr)
        let b = slow(arr)

        if a != b:
            print("HI")
            print(1)
            print(arr.len, K.len)
            print(arr.map(.0))
            print(arr.map(.1))
            print("expected {b} but got {a}")
            return

if false:
    stress()
    return

let (n, k): (Int, 1..=20) = read()

domain K = 0..k
type A = K.subsets

let arra: [n]A = read()
let arrb: [n]A = read()

print(fast(zip(arra, arrb).collect()))
