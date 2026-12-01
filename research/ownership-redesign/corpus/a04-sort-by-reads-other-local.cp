// expect: ok
// idiom: A4
let key = [5, 3, 9]
var idx = [0, 1, 2]
idx.sort(by: i => key[i])
print(idx)
