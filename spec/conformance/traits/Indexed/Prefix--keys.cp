// expect: ok, output "4 3"
// engines: next
let pre = [3, 1, 2].scan(+)
print(pre.keys.len, pre.keys.nth(3))
