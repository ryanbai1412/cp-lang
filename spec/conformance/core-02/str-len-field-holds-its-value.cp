// expect: R0201 (checked)
// rule: 02.3.2
// A field written `Str(len: ..)` holds the value a constructor gives it to the length range, and
// a later store into a `var` one too.
struct Tag:
    var name: Str(len: 1..=3)
var t = Tag(name: "ab")
t.name = "abc"
print(t.name)
t.name = "abcd" // <- here
print(t.name)
