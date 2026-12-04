// expect: ok, output "0 1\n1 2\n2 0"
// engines: next
// The positions in ring order from its start.
let r = [1, 2, 3].ring.windows(2)
for w in r:
    var ks: List<Int> = []
    for k in w: ks.push(k)
    print(ks)
