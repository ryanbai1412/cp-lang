// expect: ok, output "2"
// rule: 01.6.1
fn size<P>(a: P) -> Int = 2
const P = size(1)
print(P)
