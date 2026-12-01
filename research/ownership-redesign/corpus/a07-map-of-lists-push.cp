// expect: ok
// idiom: A7
var m = Map<Int, List<Int>>()
m[1] = List()
m[1].push(5)
print(m[1])
