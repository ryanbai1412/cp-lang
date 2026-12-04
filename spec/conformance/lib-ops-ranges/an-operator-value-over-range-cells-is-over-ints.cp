// expect: ok, output "3 6"
// rule: 04.4.24
// Arithmetic on range types yields `Int`, so `+` and `^` passed as values fold and scan range cells as `a + b` adds two of them.
let a: List<-1000..=1000> = [1, 2]
let b: List<0..=100> = [4, 2]
print(a.scan(+).cut(2), b.fold(^)!)
