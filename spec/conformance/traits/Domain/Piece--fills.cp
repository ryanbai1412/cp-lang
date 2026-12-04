// expect: ok, output "YES NO"
// engines: next
// `D.fills(n)`: whether `n` values, one per position, fill `D` (R02.8.2): `n == D.count`.
domain V = 0..3
print(yes(Piece<V>.fills(6)), yes(Piece<V>.fills(5)))
