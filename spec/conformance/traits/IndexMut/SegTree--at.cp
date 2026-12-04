// expect: ok, output "12 16"
// engines: next
// `st[i] += y` writes position `i` through `at`, and the folds see it.
var s = SegTree(+, [1, 2, 3])
s[1] += 10
print(s[1], s.all)
