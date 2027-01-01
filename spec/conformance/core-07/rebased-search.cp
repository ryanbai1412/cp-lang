// expect: ok, output "1 1 10"
// input: "5\n"
// rule: R07.9.8
let n = read<Int>()
let rows = [[i for i in 0..n] for j in 0..n]
let a = rows.rebase.rfind(x => x.len == 0)
let b = rows.rebase.rev.find(x => x.len == 0)
var total = 0
for (i, x) in rows.rebase.items:
    total += x[i.ord]
print(Int(a == None), Int(b == None), total)
