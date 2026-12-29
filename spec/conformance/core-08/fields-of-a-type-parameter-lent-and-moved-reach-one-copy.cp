// expect: ok, output "3\n4\n1"
// rule: 08.2.13
// engines: next
// A lent local and a moved fresh value both meet the field-wise bound the one checked body reads.
fn n<Ss>(..xs: Ss) -> Int where fields(Ss): Sized:
    var k = 0
    for f in fields(xs): k += f.len
    k
let a = [4]
print(n(a, [5, 6]))
print(n([7, 8, 9], a))
print(a.len)
