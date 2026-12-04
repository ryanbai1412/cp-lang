// expect: ok, output "2 3"
// engines: next
// `st[i]` reads position `i`, as `get`.
let s = SegTree(+, [1, 2, 3])
print(s[1], s[2])
