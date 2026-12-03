// expect: ok, output "33554431 49"
// rule: 02.10.3
// A constant a range type ends at may be built from other constants.
const L = 25
const FULL = (1 << L) - 1
const TOP = 2 * L - 1
type Word = 0..=FULL
let w: Word = FULL
let t: 0..=TOP = TOP
print(w, t)
