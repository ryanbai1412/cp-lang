// expect: ok, output "2 1 0 2"
// engines: next
// `c[k]`: the count of `k`, the default when absent, read without inserting.
let c = Counter.of([2, 1, 2])
print(c[2], c[1], c[9], c.len)
