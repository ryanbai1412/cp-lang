// expect: ok, output "YES NO YES"
// rule: 04.4.30
// A list's own domain is an integer range, so its `?` positions compare with `?Int`s either way.
let xs = [3, 1, 4, 1, 5]
let ps = xs.prev_smaller()
let want: ?Int = Some(1)
print(yes(ps[2] == want), yes(ps[3] == want), yes(want == ps[2]))
