// expect: ok, output "3\n0 1 2\n4"
// rule: R04.2
// The written bound lets the body walk V in both loops and comprehensions.
fn size<V: Domain>() -> Int:
    var n = 0
    for v in V:
        n += 1
    n
fn ords<V: Domain>() -> List<Int> = [v.ord for v in V]
domain V = 0..3
domain W = 2..6
print(size<V>())
print(ords<V>())
print(size<W>())
