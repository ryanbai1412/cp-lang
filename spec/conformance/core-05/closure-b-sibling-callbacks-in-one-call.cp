// expect: ok, output "5"
// rule: 05.10.4
// Mo's shape: two closures writing `total` go to one call; the callee reaches them one call at a time.
fn sweep(n: Int, add: Int -> (), remove: Int -> ()):
    for i in 0..n:
        add(i)
    remove(0)
    remove(1)
var total = 0
sweep(4, i => total += i, i => total -= i)
print(total)
