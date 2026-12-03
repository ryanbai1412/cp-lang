// expect: ok, output "10 13 14"
// rule: 05.11.1
// input: "3 7\n"
// Top-level `let`s are visible to every fn, a destructured one too: each name it binds is a
// top-level value, and a `var` among them is one a fn may write.
let (n, (var q, k)) = (read<Int>(), (read<Int>(), 2))
fn total() -> Int:
    q += 1
    n + q + k
print(n + q, total(), total())
