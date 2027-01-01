// expect: E0602
// A helper invokes a stored callback. The factory may return a writer.
var xs = [1, 2, 3]
fn choose(b: Bool) -> Int -> ():
    if b: return (x: Int) => xs.push(x)
    (x: Int) => ()
let action = choose(xs.len > 5)
fn run(x: Int):
    action(x)
for x in xs:
    run(x)  // <- here
