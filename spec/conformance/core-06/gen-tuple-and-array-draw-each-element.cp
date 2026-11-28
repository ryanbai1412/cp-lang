// expect: ok, output "3 4 2 7 7 YES"
// rule: 06.4.3
// A tuple type draws each item by its own type and `[D]E` each element; a range type draws a position.
let t = gen<(3..=3, 4..=4)>()
let r: 2..=2 = gen()
domain Two = 0..2
type Seven = 7..=7
let a = gen<[Two]Seven>()
let w = gen<(Bool, 1..=9, 0..2)>()
print(t.0, t.1, r, a[0], a[1], yes(1 <= w.1 and w.1 <= 9))
