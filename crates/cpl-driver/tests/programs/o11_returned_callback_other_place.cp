// expect: ok, output "1 2 3"
// A returned writer can run while another list is being walked.
var xs = [1, 2, 3]
var ys: List<Int> = []
fn choose(b: Bool) -> Int -> ():
    if b: return (x: Int) => ys.push(x)
    (x: Int) => ()
let action = choose(xs.len > 0)
for x in xs: action(x)
print(ys)
