// expect: ok, output "2"
// rule: 01.8.6
// `l max= e ?? 0` coalesces `e`, a `?Int`, before the compound assignment.
let xs = [1, 2]
var l = 0
l max= [x for x in xs].max() ?? 0
print(l)
