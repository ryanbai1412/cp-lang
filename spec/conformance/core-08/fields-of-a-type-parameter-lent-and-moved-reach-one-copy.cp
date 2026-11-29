// expect: ok, output "3\n4\n1"
// rule: 08.2.13
// engines: next
// A lent local and a moved fresh value reach the same copy: the copy's types are its parameters'.
fn n<Ss>(..xs: Ss) -> Int:
    var k = 0
    for f in fields(xs): k += f.len
    k
let a = [4]
print(n(a, [5, 6]))
print(n([7, 8, 9], a))
print(a.len)
