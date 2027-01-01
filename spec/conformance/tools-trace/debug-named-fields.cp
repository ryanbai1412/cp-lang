// expect: ok, output "1 2"
// rule: trace.4
// tool: run
// has: "s = (cost: 7, seen: true, next: None)"
// has: "r = (best: (cost: 7, seen: true, next: None), path: [1, 2])"
struct State(cost: Int, seen: Bool, next: ?Int)
let s = State(7, true, None)
debug(s)
let r = (best: s, path: [1,2])
debug(r)
print(r.path)
