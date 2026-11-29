// expect: ok, output "3 [98, 99]\n[1, 3, 5]\n[0, 1]"
// rule: 07.7.3
// On a `Seq` that isn't `Indexed`, `take`/`drop` give `Clipped`, `Seq`'s default `Taken`: it stops the source once it has `k`, so an endless generator is fine.
fn nat() -> yields Int:
    for i in 0..100: yield i
fn up() -> yields Int:
    var i = 0
    while true:
        yield i
        i += 1
print(nat().take(3).sum(), nat().drop(98).collect())
print(nat().filter(x => x % 2 == 1).take(3).collect())
print(up().take(2).collect())
