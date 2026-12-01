// expect: ok, output "4"
// rule: 05.10.3 05.10.5
fn depth_sum(adj: List<List<Int>>) -> Int:
    var total = 0
    fn go(v: Int, d: Int):
        total += d
        for u in adj[v]:
            go(u, d + 1)
    go(0, 0)
    total
print(depth_sum([[1, 2], [3], [], []]))
