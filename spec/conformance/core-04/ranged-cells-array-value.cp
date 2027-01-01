// expect: ok, output "90 4\n3 4"
// rule: 04.4.24
fn widen(xs: [2]0..50) -> [2]0..100 = xs.clone()
let small: [2]0..50 = [3, 4]
var large = widen(small)
large[0] = 90
print(large)
print(small)
