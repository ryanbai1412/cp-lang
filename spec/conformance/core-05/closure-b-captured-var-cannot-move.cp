// expect: E0607
// rule: 05.10.2
var xs = [1]
let f = () => xs.len
let ys = xs // <- here
print(f(), ys.len)
