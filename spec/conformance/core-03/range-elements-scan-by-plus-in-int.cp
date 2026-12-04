// expect: ok, output "2000 1000"
// rule: 03.1.7
// A scan over range elements accumulates in what `+` chooses, `Int`, so its sums leave the range.
let a: List<-1000..=1000> = [1000, 1000]
let p = a.scan(+)
print(p.all, p.fold(0..1))
