// expect: ok, output "0 1 2\n1 2\n3 2\n"
// rule: 04.4.8
// `V(0)..3` with `V = 0..3` ends at the cut past `V`'s last position, which is no value of `V`: the range holds every position, as `V(1)..` and `V(1)..=V(2)` hold the last.
domain V = 0..3
print(List(Int(v) for v in V(0)..3))
print(List(Int(v) for v in V(1)..=V(2)))
print((V(0)..3).len, (V(1)..).len)
