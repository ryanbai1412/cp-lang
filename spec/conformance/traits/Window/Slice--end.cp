// expect: ok, output "4 3"
// engines: next
let xs = [10, 20, 30, 40, 50]
let sl = xs[1..4]
print(sl.end, sl.window(0, 2).end)
