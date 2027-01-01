// expect: ok, output "8"
// rule: 05.3.5
// input: "8\n"
let n = read<Int>()
domain V = 0..n
domain I = 0..1
var table: [I, I]Bitset<V> = Bitset<V>.new()
var total = 0
for k in V:
    table[I(0), I(0)].add(k)
    if k in table[I(0), I(0)]: total += 1
print(total)
