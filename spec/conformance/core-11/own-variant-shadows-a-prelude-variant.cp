// expect: ok, output "2 1"
// rule: 11.2.3 02.7.1
// std's `Curved` has a variant `Right`; the program's own enum's `Right` shadows it.
enum Side = Left | Right
var h: [Side]Int = 0
h[Right] = 2
let d = match Right:
    Left => 0
    Right => 1
print(h[Left] + h[Right], d)
