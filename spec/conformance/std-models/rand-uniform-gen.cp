// expect: ok, output "ok"
// brute: gen
// `Uniform.gen`, the default a declared domain draws with, against a count of each value over
// 6000 draws: every value of the domain turns up between 800 and 1200 times.
domain V = 0..6
var count = [V] _ => 0
for _ in 0..6000:
    count[gen<V>()] += 1
let ok = [c for c in count].all(c => c >= 800 and c <= 1200)
print(if ok: "ok" else: "bad {count}")
