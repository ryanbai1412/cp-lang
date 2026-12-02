// expect: ok, output "0 8"
let s = [3, 1, 4].scan(+)
print(s.cut(0), s.cut(3))
