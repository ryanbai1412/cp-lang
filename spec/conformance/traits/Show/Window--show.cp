// expect: ok, output "3 elements"
// engines: next
var w = Window(+)
for x in [3, 5, 2]: w.push(x)
print(w)
