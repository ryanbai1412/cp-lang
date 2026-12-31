// expect: ok, output "YES NO"
// engines: next
domain V = 0..3
print(yes(Piece<V>.covers(0, 6)), yes(Piece<V>.covers(1, 6)))
