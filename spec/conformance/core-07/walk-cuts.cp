// expect: ok, output "0 0\n12 13\n4\n2 7\n1 6\n10 5"
// rule: 07.1.3 07.7.3
var pulled = 0
fn naturals() -> yields Int:
    var n = 0
    while true:
        pulled += 1
        yield n
        n += 1
print(naturals().map(x => x + 10).take(0).count(), pulled)
print(naturals().map(x => x + 10).drop(2).take(2).collect())
print(pulled)
let xs = [5, 6, 7, 8]
for (i, x) in xs.rev.items.drop(1).take(2): print(i, x)
let indexed = [0, 1, 2]
print(indexed.map(x => 10 / x).drop(1))
