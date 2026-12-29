// expect: ok, output "3\n2\n3"
// rule: 08.2.13
// engines: next
// Two placed arguments, lent into the walk, and the same one twice: each field is a `Sized`.
fn n<Ss>(..xs: Ss) -> Int where fields(Ss): Sized:
    var k = 0
    for f in fields(xs): k += f.len
    k
let a = [4]
let b = [5, 6]
print(n(a, b))
print(n(a, a))
print(a.len + b.len)
