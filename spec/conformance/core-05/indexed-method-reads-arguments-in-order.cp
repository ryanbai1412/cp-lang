// expect: ok, output "30 30"
// rule: 05.8.2 12.4.6
struct Counter:
    var val: Int
    fn bump(mut self, a: Int, b: Int) -> Int:
        val += 10 * a + b
        val
var xs = [Counter(7)]
var i = 2
fn arg() -> Int:
    i = 1
    3
let result = xs[0].bump(i, arg())
print(result, xs[0].val)
