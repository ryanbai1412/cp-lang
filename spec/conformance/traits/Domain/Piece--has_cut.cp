// expect: ok, output "YES NO YES"
// engines: next
domain V = 0..3
print(yes(Piece<V>.has_cut(6)), yes(Piece<V>.has_cut(7)), yes(Int.has_cut(-1)))
