// expect: ok, output "2 1 2 3"
// engines: next
// Walked by length, then left end: 0..1 1..2 2..3 0..2 1..3 0..3.
domain V = 0..3
let p = Piece<V>.nth(4)
print(p.len, p.first, p.last, Piece<V>.nth(5).len)
