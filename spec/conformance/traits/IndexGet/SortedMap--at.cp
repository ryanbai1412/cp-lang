// expect: ok, output "30 10"
// engines: next
var m: SortedMap<Int, Int> = SortedMap()
m.set(3, 30)
m.set(1, 10)
print(m[3], m[1])
