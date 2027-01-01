// expect: ok, output "6"
// rule: 04.2.1
if true:
    fn walk(n: Int) -> Int:
        if n == 0: return 0
        domain D = 2..n+2
        let xs = [D] i => i.ord
        xs.len + walk(n - 1)
    print(walk(3))
