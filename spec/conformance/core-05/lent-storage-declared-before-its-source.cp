// expect: ok, output "a bc d"
// rule: 05.7.8
// gap: lent storage before its source and lent slices as values (decision 760) are not implemented yet
// Storage may be declared before its source in the same block (decision 760): there are no destructors, and the lend freezes `s` while `words` lives.
var words = List<Str>()
let s = "a,bc,d"
var l = 0
while l < s.len:
    let j = s[l..].search(',') ?? s.len
    words.push(s[l..j])
    l = j + 1
print(words)
