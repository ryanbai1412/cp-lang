// expect: ok, output "0 a\n1 b\n2 c"
// engines: next
var s = "abc"
for (k, ch) in s.items: print(k, ch)
