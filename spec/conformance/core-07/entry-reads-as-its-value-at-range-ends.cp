// expect: ok, output "25 3 9"
// rule: R06.4.12
let a = [7, 3, 5]
print((a.min()!..=a.max()!).sum(), (0..a.min()!).sum(), (a.max()!..=a.sum()).first_true(c => c >= 9)!)
