// expect: ok, output "2 2"
// rule: trace.4
// tool: run
// has: "Deque(n=2, front=Some(1), back=Some(3))"
// has: "Bitset(n=5, set=[2])"
// has: "Counter({1: 2})"
var q = Deque<Int>()
q.push(1)
q.push(3)
var b = Bitset<0..5>()
let _ = b.add(2)
var c = Counter([1,1])
debug(q, b, c)
print(q.len, c[1])
