// expect: ok, output "9 12 36 3 3 2"
// rule: 06.4
// A `for` clause's `if` filters each element as it comes, over any `Seq`: a list,
// a range, a generator and a method's view; a filter is one condition, and `continue` and `break`
// in the body leave the element and the loop as in an unfiltered `for`.
fn evens(n: Int) -> yields Int:
    for i in 0..n: yield 2 * i
let xs = [1, 2, 3, 4, 5, 6]
var a = 0
for x in xs if x % 2 == 1: a += x
var b = 0
for i in 0..5 if i > 0 and i % 2 == 1: b += i * 3
var c = 0
for e in evens(10) if e % 3 == 0: c += e
var d = 0
for x in xs if x > 1:
    if x == 3: continue
    if x == 6: break
    d += 1
var k = 0
let os = [Some(1), None, Some(3), None, Some(5)]
for o in os if o is Some(_): k += 1
var m = 0
for x in xs.filter(y => y > 2) if x < 5: m += 1
print("{a} {b} {c} {d} {k} {m}")
