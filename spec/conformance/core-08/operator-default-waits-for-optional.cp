// expect: ok, output "4"
// rule: 08.2.11
// A later push picks the optional minimum before integer defaults settle.
var w = Window(min)
w.push(Some(7))
w.push(None)
w.push(Some(4))
print(w.all!!)
