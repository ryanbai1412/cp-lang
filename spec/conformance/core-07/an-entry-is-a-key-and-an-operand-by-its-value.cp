// expect: ok, output "7 7\n4"
// rule: R06.4.12
// An entry indexes by its value, also in generic code keyed by `D`, and is a struct operator's
// right side by its value (decision 810).
fn f<D>(pts: [D]Int, lo: List<D>) -> Int = pts[lo.last!]
print(f([1, 0, 7], [0, 2]), [1, 0, 7][[0, 2].last!])
let y = [Mod<7>(2), Mod<7>(3)]
print(Mod<7>(5) / y.last!)
