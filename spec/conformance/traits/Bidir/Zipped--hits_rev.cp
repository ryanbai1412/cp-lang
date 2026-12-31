// expect: ok, output "9 1\n5 0"
// engines: next
for (q, h) in zip([5, 9], [1, 2]).hits_rev(): print(q._0, h.key)
