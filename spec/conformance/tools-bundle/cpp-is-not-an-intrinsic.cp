// expect: E0501
// rule: 12.14.1 bundle.5
// A foreign body cannot select an intrinsic even if its entire text is a known id.
fn bump(x: Int) -> Int = @cpp("bit_ceil") // <- here
print(bump(7))
