// expect: E0601
// rule: 05.8.2
fn reset(mut i: Int, j: Int):
    i = j
var a = [1, 2, 3]
var i = 0
let j = 2
if i != j:
    reset(mut i, j)
    swap(mut a[i], mut a[j]) // <- here
