// expect: E0303
// rule: 08.2.5
// `Str` declares no generics, so `Str<1..=3000>` is not a length bound (that is `Str(len: 1..=3000)`, R02.3.2).
let s: Str<1..=3000> = read() // <- here
print(s.len)
