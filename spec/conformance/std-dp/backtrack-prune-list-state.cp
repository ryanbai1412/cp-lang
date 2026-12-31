// expect: ok, output "0 1 2 21 22"
// rule: 06.3.4
// A list state is steered like a plain one: pruning `[1]` skips its children.
fn code(p: List<Int>) -> Int:
    var c = 0
    for x in p: c = 10 * c + x
    c

var seen: List<Int> = []
for s in backtrack([], (p: List<Int>) => if p.len < 2: [p + [1], p + [2]] else: []):
    seen.push(code(s.state))
    if s.state == [1]: s.prune()
print(seen)
