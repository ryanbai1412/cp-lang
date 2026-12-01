// expect: ok, output "7"
// (spec) R05.7.8 (verify)
// Decision 759: the closure only reads the local and is made at its last use, so it moves in.
fn mk(n: Int) -> (Int, Int -> Int):
    var k = n
    k += 1
    (1, x => x + k)
let (a, f) = mk(5)
print(f(1))
