// expect: ok, output "30 40"
// engines: next
// A slice's window counts from the slice's own start.
let xs = [10, 20, 30, 40, 50]
let sl = xs[1..5]
print(sl.window(1, 3))
