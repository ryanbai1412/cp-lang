// expect: ok, output "1\n0 2\n3\n1 3 | 0 2 | 0"
// rule: 07.5.11
// `buckets` takes any indexed view, so `a.map(key).buckets()` groups by a derived key.
domain D = 0..4
domain K = 0..3
let a: [D]K = [K(1), K(0), K(1), K(2)]
print(a.buckets())
let b = a.map(k => if Int(k) == 1: K(1) else: K(0)).buckets()
print(b[K(0)], "|", b[K(1)], "|", b[K(2)].len)
