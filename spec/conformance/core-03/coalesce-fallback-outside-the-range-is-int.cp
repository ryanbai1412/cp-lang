// expect: ok, output "-1 7 9"
// rule: 03.1.7
// input: "3 7 9\n"
// A value of a range type is an `Int` wherever it is read: `?? -1` on a `?(1..=9)` gives an
// `Int`, and a fallback inside the range keeps the range.
domain V = 0..3
let a = read<[V]1..=9>()
let none = a.filter(x => x > 9).max() ?? -1
let some = a.filter(x => x > 5).min() ?? -1
let kept: 1..=9 = a.filter(x => x > 7).max() ?? 1
print(none, some, kept)
