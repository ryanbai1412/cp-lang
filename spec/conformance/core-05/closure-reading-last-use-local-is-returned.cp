// expect: ok, output "0"
// rule: 05.10.2
// gap: last-use captures moving into closures (decision 759) are not implemented yet
// The lambda is made at `c`'s last use and only reads it, so `c` moves in and the lambda can be returned (decision 759).
fn counter() -> (() -> Int):
    var c = 0
    () => c
print(counter()())
