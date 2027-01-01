// expect: ok, output "8 6"
// rule: 12.4.13
fn second<D, T, S: Indexed<D, T>>(s: S) -> lends T = s.nth(1)
let s = [5, 6, 7, 8]
print(second(s[2..]), second(s))
