// expect: ok, output "0\n3\n4\n6"
// engines: next
let pre = [3, 1, 2].scan(+)
for t in pre: print(t)
