// expect: error E0602
// idiom: R6
var xs = [3, 1, 2]
xs.sort(by: x => xs.len - x)
print(xs)
