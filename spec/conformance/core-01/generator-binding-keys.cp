// expect: ok, output "19 38 4 8 32 2 8 8 5 2 3 4 6 3 7 21 3 2 19 5 25 1"
// rule: 01.10.1 07.9.8
use std.seq.{first}
let xs = [17, 12, 19]
let hit = max(x * 2 for x in xs)!
var calls = 0
fn product(i: Int, j: Int) -> Int:
    calls += 1
    i * j
let pair = max(product(i, j) for i in 2..5, j in 7..9)!
// Keep the first binding even after a later clause shadows its name.
let shadow = max(i for i in 2..5, i in 7..9)!
let pick = min(a - b for (a, b) in [(8, 3), (5, 2), (9, 7)] if a < 9)!
let last = max(1 for i in 2..5, ties: Ties.Last)!
let full = calls
calls = 0
let found = find(product(i, j) for i in 2..5, j in 7..9, x => x > 20)!
let direct = find(x > 18 for x in xs)!
let searched = calls
calls = 0
let head = first(product(i, i) for i in 2..10 if i > 4)!
print(hit.key, hit.val, pair.key, pair.val, shadow.key, shadow.val, pick.key, pick.val, last.key, full, found.key, found.val, searched, direct.key, direct.val, head.key, head.val, calls)
