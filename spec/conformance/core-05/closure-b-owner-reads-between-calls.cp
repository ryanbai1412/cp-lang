// expect: ok, output "3"
// rule: 05.10.3
// The owner reads `cur` between calls to `add`, which writes it.
fn run() -> Int:
    var best = 0
    var cur = 0
    fn add(x: Int):
        cur += x
    for x in [3, -5, 4]:
        add(x)
        if cur > best:
            best = cur
    best
print(run())
