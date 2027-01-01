// expect: ok, output "8450"
// input: "65\n"
// Recount after a word operation and query both sides of every cut.
use std.bitset.{DynBitset}
let n = read<Int>()
domain D = 0..n
var fixed = Bitset<D>.full()
fixed.intersect(Bitset<D>.full())
let dynamic = DynBitset.full(n)
var total = 0
for i in D:
    total += fixed.len + fixed.count_below(i) + dynamic.count_range(i.ord..n)
print(total)
