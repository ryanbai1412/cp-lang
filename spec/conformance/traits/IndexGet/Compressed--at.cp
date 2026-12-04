// expect: ok, output "10 30 3"
// engines: next
// `xs[i]` is the value at index `i`.
let (C, c) = [30, 10, 20, 10].compress()
print(c[C(0)], c[C(2)], C.count)
