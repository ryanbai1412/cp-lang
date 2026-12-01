// expect: ok
// idiom: A3
fn g(n: Int) -> Int:
    var low = [0 for _ in 0..n]
    var seen = [false for _ in 0..n]
    fn dfs(p: Int, u: Int):
        seen[u] = true
        low[u] = u
        if p >= 0: low[p] min= low[u]
    dfs(-1, 0)
    dfs(0, 1)
    low[0]
print(g(3))
