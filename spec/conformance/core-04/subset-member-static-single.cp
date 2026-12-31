// expect: ok, output "4 8"
// rule: 06.4.16 04.2.27
// The domain's static constructor makes one mask; walking it still visits all masks.
fn probe<K: Domain>(i: K):
    let bit: K.subsets = K.subsets.single(i)
    var total = 0
    for s in K.subsets: total += 1
    print(bit.ord, total)

domain Bits = 0..3
probe(Bits(2))
