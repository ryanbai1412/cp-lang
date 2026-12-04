// expect: ok, output "2 20 30"
// engines: next
// A window is lent and keeps its source's keys.
let xs = [10, 20, 30, 40]
let w = xs.window(1, 3)
print(w.len, w[1], w[2])
