// expect: E0602
// rule: 05.7.3
// A generator value made from a lent argument is lent: its source can't be written before the walk.
fn evens(xs: List<Int>) -> yields Int:
    for x in xs:
        if x % 2 == 0: yield x
var a = [1, 2]
let g = evens(a)
a.push(4) // <- here
for x in g: print(x)
