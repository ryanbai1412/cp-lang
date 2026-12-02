// expect: ok, output "1 2 0\n5 3"
// rule: 02.4.10
// A `mut self` method on `x!` writes the payload of a field or an element (R02.4.10).
struct S(vals: List<?List<Int>>, slot: ?List<Int>)
var s = S([Some([1]), None], Some([4]))
s.vals[0]!.push(2)
s.slot!.push(3)
s.slot![0] = 5
print(s.vals[0]!, (s.vals[1] ?? []).len)
print(s.slot!)
