// expect: ok, output "12 6 -30 5"
// rule: 04b.1.5
// `Int`'s cuts are every integer, so they have no count: a table over a run of them keeps its
// run, as one over a run of `Int`s does, and a declared domain's keeps only its storage.
fn total<D: Ordered>(a: [D]Int) -> Int:
    let ks = a.keys
    var p = [ks.start..=ks.end] _ => 0
    for i in ks: p[i.r] = p[i.l] + a[i]
    p[ks.end] - p[ks.start]
domain V = 0..3
let xs = [1, 4, 5, 2]
let ks = xs.keys
print(total(xs), total([V] v => Int(v) + 1), total([-2..1] k => k * 10), ([ks.start..=ks.end] c => Int(c)).len)
