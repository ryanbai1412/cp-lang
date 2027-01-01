// expect: ok, output "R 3 X L YES"
// rule: 04.2.13
// A fieldless enum is a domain: `try_nth`, `wrap` and `nth` count its variants by ordinal.
enum Shape = L | R | X
print(Shape.try_nth(1)!, Shape.all.len, Shape.wrap(-1), Shape.nth(0), yes(Shape.try_nth(3) == None))
