// expect: ok, output "5\ng\n6"
// rule: 01.6.5
// A statement `match` gives no value, so its arms need not agree: last in a loop body,
// or before another line.
enum Step = Apply(id: Int) | Query(t: Int)
fn f(x: Int) -> Bool = x > 0
var n = 0
for s in [Step.Apply(1), Step.Query(2)]:
    match s:
        Apply(id) =>
            n += id
            f(id)
        Query(t) =>
            n += t
var i = 0
while i < 2:
    i += 1
    match Step.Query(i):
        Apply(_) => f(1)
        Query(t) => n += t
fn g(s: Step):
    match s:
        Apply(id) => f(id)
        Query(t) => print(t)
    print("g")
g(Step.Query(5))
print(n)
