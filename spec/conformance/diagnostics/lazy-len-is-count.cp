// expect: E0203
// has: "`len` is spelled `count`: `xs.filter(x => x > 2).count()`"
// A lazy sequence stores no length; `@aka(len)` on `Seq.count` names the walk that counts it (R12.13.1).
let xs = [1, 5, 7]
print(xs.filter(x => x > 2).len)  // <- here
