// expect: ok, output "2"
// rule: 06.1.6
// A call's labels fill only the positions its positional arguments leave: `pick(y: 5, tag: 0)`
// gives no `x`, so it is the overload with no positions, not the one whose `x` it skips.
fn pick(x: Int, y: Int = 0; tag: Int) -> Int = 1
fn pick(; y: Int = 0, tag: Int) -> Int = 2
print(pick(y: 5, tag: 0))
