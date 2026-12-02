// expect: E0604
// rule: R05.9.2
// A generator yields owned or read-lent items; a writable place is a `lends mut` fn's
// result, one per call (decision 763).
fn each(mut xs: List<Int>) -> yields lends mut Int: // <- here
    yield 1
var a = [1]
for x in each(mut a):
    print(x)
