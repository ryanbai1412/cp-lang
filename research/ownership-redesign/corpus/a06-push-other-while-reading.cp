// expect: ok
// idiom: A6
let a = [1, 2, 3]
var b = List<Int>()
for x in a: b.push(x * 2)
print(b)
