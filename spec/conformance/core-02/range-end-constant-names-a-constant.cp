// expect: ok, output "33554431 49"
// rule: 01.6.1
// `const N = e` is a compile-time constant, so one built from other constants ends a range type.
const L = 25
const FULL = (1 << L) - 1
const TOP = 2 * L - 1
type Word = 0..=FULL
let w: Word = FULL
let t: 0..=TOP = TOP
print(w, t)
