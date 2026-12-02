// expect: ok, output "6 0 8"
// rule: 02.4.10
// `x!` on an element is its payload place: `m[i]! += 1` writes in place (R02.4.10).
var m: List<?Int> = [Some(1), None, Some(3)]
m[0]! += 5
m[2]! = 7
m[2]! += 1
print(m[0]!, m[1] ?? 0, m[2]!)
