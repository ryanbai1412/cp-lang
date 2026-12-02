// expect: ok, output "3 1 2"
// rule: 04.2.24
// input: "bab\n"
// A word read as `Str` converts to `Letter`s, each character checked into the domain.
domain Letter = 'a'..='z'
let s = List(Letter(c) for c in read<Str>())
print(s.len, count(c == Letter('a') for c in s), count(c == Letter('b') for c in s))
