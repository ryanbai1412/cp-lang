// expect: ok, output "2 5"
// rule: R05.10.2
// A closure over a generator's `var` that `map` hands back to the generator itself never outlives its frame; only one yielded and kept past the walk does.
fn g() -> yields Int:
    var spare = [5, 3, 4]
    spare[0] = 2
    yield (0..3).map(i => spare[i]).min() ?? 0
    yield (0..3).map(i => spare[i] + 1).max() ?? 0
let xs = List(g())
print(xs[0], xs[1])
