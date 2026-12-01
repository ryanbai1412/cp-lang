// expect: ok
// idiom: A7
var h = Heap<List<Int>>()
h.push([3, 1])
h.push([1, 2])
print(h.pop()!)
