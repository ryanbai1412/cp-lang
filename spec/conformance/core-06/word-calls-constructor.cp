// expect: ok, output "8 4"
// rule: 06.4.15
// `@word(prefix)` on std's `Prefix`: `prefix(a)` calls its constructor, as `Prefix(a)` does.
let p = prefix([3, 1, 4])
let q = Prefix([3, 1, 4])
print(p.cut(3), q.cut(2))
