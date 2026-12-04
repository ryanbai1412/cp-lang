// expect: R0201 (checked)
// rule: 02.3.2
// A parameter written `Str(len: ..)` holds its argument to the length range at the call, and its
// ends may name an earlier parameter.
fn fits(n: Int, s: Str(len: n..=n)) -> Int:
    s.len
print(fits(2, "ab"))
print(fits(2, "abc")) // <- here
