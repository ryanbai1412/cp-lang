// expect: ok, output "1 2\nu v\n3\n9"
// rule: 08.2.12
// engines: next
// `fields(a, b)` walks two values of one type in step, binding a tuple; a record walks too.
struct P(x: Int, name: Str)
let a = P(1, "u")
let b = P(2, "v")
for (x, y) in fields(a, b):
    print("{x} {y}")
let r = (lo: 3, hi: 9)
for f in fields(r): print(f)
