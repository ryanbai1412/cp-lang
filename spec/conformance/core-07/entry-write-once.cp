// expect: ok, output "3 6 2 2"
// rule: R07.9.11
var vals = [3, 1, 1]
var seen = 0
fn matches(x: Int) -> Bool:
    seen += 1
    x == 1
vals.find(matches)! += 5
vals.last! = 2
print(vals[0], vals[1], vals[2], seen)
