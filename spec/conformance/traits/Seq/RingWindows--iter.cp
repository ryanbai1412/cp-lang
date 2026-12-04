// expect: ok, output "0 1\n1 2\n2 0"
// engines: next
// One window of `k` per start position, wrapping.
for w in [1, 2, 3].ring.windows(2): print(w.each().collect())
