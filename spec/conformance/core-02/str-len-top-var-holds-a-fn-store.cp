// expect: R0201 (checked)
// rule: 02.3.2
// A top-level `var` written `Str(len: ..)` holds a store a fn makes to it to the length range,
// as it holds one at the top level.
var name: Str(len: 1..=3) = "a"
fn rename(to: Str):
    name = to.clone() // <- here
rename("abc")
print(name)
rename("abcd")
print(name)
