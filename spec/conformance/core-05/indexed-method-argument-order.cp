// expect: ok, output "1\n2\n1\n2\n12 17"
// rule: 05.8.2 12.4.6
struct Counter:
    var val: Int
    fn bump(mut self, n: Int) -> Int:
        val += n
        val
var xs = [Counter(7), Counter(5)]
fn key() -> Int:
    print(1)
    0
fn arg() -> Int:
    print(2)
    xs[1].val
let result = xs[key()].bump(arg())
xs[key()].bump(arg())
print(result, xs[0].val)
