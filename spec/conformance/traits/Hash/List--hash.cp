// expect: ok, output "YES YES 5"
// engines: next
// Element by element, as an array.
domain V = 0..2
let a: [V]Int = [1, 2]
var m = HashMap<List<Int>, Int>()
m[[1, 2]] = 5
print(yes([1, 2].hash() == a.hash()), yes([1, 2].hash() != [2, 1].hash()), m[[1, 2]])
