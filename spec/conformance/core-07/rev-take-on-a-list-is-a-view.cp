// expect: ok, output "[5, 4] [2, 1]\n[4, 3]\n[9, 8] [4, 3, 2]\n[50, 40] 50\n[1, 2, 3, 4, 5]"
// rule: 07.4.7
// An `Indexed`'s reverse is `Rev<S>` and its `take`/`drop` are `Rev<Slice<S>>`, views that keep the source's keys; a `Range` answers a `Range`.
let a = [1, 2, 3, 4, 5]
print(a.rev.take(2).collect(), a.rev.drop(3).collect())
print([k for (k, _) in a.rev.take(2).items])
let r = 2..10
print(r.rev.take(2).collect(), r.drop(6).rev.collect() + [2])
print(a.map(x => x * 10).rev.take(2).collect(), a.map(x => x * 10).rev.nth(0))
print(a.rev.rev.collect())
