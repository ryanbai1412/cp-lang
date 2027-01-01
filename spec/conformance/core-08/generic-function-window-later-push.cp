// expect: ok, output "left"
// rule: 08.1.10
fn first<T: Clone>(a: T, b: T) -> T = a.clone()
var w = Window(first)
w.push("left")
w.push("right")
print(w.all!)
