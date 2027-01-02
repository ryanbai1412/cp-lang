// expect: ok, output "YES 2 YES"
// engines: next
let s = gen<Str>(len: 3..=5, of: "ab")
let t = gen<Str of "xy">(len: 2..=2)
print(yes(3 <= s.len and s.len <= 5 and s.all(c => c == 'a' or c == 'b')), t.len, yes(t.all(c => c == 'x' or c == 'y')))
