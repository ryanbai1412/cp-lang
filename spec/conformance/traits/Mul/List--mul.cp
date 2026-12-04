// expect: ok, output "1 2 1 2 1 2 0"
// engines: next
// A negative `n` gives `[]`.
print([1, 2] * 3, ([7] * -1).len)
