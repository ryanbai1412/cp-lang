// expect: ok, output "0 7|1 8\n5 3|6 1\n0 4|1 3"
// rule: std.seq.keyed
// `keyed(keys:)` gives the k-th element the k-th key of `keys`: a counter from 0 by default,
// any positional sequence when given, on a generator and after `.rev` too.
fn g() -> yields Int:
    yield 7
    yield 8
print("|".join(["{k} {x}" for (k, x) in g().keyed().items]))
print("|".join(["{k} {x}" for (k, x) in [3, 1].keyed(keys: 5..).items]))
print("|".join(["{k} {x}" for (k, x) in [3, 4].rev.keyed().items]))
