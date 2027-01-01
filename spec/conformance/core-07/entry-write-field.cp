// expect: ok, output "4 8 3"
// rule: R07.9.11
struct Box:
    var vals: List<Int>
var b = Box([4, 4, 3])
b.vals.max(ties: Ties.Last)! *= 2
print(b.vals)
