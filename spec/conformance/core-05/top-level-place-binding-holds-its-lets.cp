// expect: ok, output "2\n6 3"
// rule: 05.3.4 02.10.3
// A top-level `let p = mut m[k]` is a top value: it and the `let`s its lend holds fill their
// globals, as in a fn.
var m = HashMap<Int, Int>()
let p = mut m[3]
p += 2
print(m[3])
var a = [1, 2]
let q = mut a[0]
let x = 5
q += x
let r = mut a[1]
r += 1
print(a[0], a[1])
