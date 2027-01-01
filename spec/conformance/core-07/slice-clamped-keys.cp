// expect: ok, output "3 4"
// rule: 07.4.5 07.4.11
let a = [1, 2, 3, 4, 5]
let middle = a[1..].drop_last(1)
print(middle.take_last(2)[2], middle.drop(1).take(10)[3])
