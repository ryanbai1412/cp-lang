// expect: R0201 (checked)
// rule: 02.3.2
// A parameter written `Str of ".."` holds its argument to the alphabet at the call.
fn ones(s: Str of "01") -> Int:
    s.count(c => c == '1')
let good = "0110"
print(ones(good))
let bad = "012"
print(ones(bad)) // <- here
