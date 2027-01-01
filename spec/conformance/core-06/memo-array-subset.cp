// expect: ok, output "10 1 10\n0 0 0\n6 1 6"
// input: "3\n4\n0\n3\n"
// rule: 06.4.1
// A mask has one slot per subset, including the empty subset when n is zero.
@!multitest
let n = read<Int>()
domain K = 0..n
type Mask = K.subsets
@memo(array)
fn score(s: Mask) -> Int:
    if let i = s.first(): return Int(i) + 1 + score(s.without(i))
    0
let low = if n > 0: Mask.single(K(0)) else: Mask.empty
print(score(Mask.full), score(low), score(Mask.full))
