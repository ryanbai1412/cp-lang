// expect: ok, output "1 3 5 -1 0 5"
// rule: 04b.5.1
// Str.search and Str.rsearch take a Char element or a Str substring (find/rfind take a predicate).
let s: Str = "banana"
print(s.search("an") ?? -1, s.rsearch("an") ?? -1, s.rsearch('a') ?? -1, s.search("zz") ?? -1, s.search("") ?? -1, s.rsearch("") ?? -1)
