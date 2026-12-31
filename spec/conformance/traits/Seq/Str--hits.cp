// expect: ok, output "a 0\nb 1"
// engines: next
for (c, h) in "ab".hits(): print(c, h.key)
