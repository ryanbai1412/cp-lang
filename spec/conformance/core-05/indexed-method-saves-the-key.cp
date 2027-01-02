// expect: ok, output "10 10 5"
// rule: 05.8.2 12.4.6
struct Counter:
    var val: Int
    fn bump(mut self, n: Int) -> Int:
        val += n
        val
var xs = [Counter(7), Counter(5)]
var i = 0
fn arg() -> Int:
    i = 1
    3
let result = xs[i].bump(arg())
print(result, xs[0].val, xs[1].val)
