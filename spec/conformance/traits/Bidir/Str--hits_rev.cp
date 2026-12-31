// expect: ok, output "b 1\na 0"
// engines: next
for (c, h) in "ab".hits_rev(): print(c, h.key)
