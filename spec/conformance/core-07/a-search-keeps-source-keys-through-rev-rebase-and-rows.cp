// expect: ok, output "1 0 2\n1\n0 1\n1 2 1"
// rule: R07.3.2
// A search over a reversed view, a rebased slice or a grid row answers an entry keyed as the
// view is: `a.rev` keeps the source's keys, `rebase` keys from 0, a row keys by column.
let a = [5, 9, 2]
print(a.rev.max()!.key, a.rev.last!.key, a.rev.first!.key)
print(a.rev.find(x => x > 4)!.key)
print(a[1..].rebase.max()!.key, a[1..].rebase.last!.key)
domain R = 0..2
domain C = 0..3
var g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
g[R(1), C(1)] = 9
print(g[R(1)].max()!.key, g[R(1)].last!.key, g[R(1)].rev.max()!.key)
