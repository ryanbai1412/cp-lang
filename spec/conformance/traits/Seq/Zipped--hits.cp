// expect: ok, output "5 0\n9 1"
// engines: next
for (q, h) in zip([5, 9], [1, 2]).hits(): print(q._0, h.key)
