// expect: ok, output "yes no"
// engines: next
domain V = 0..3
let a: [V]Int = [2, 4, 6]
let yes = a.all(x => x % 2 == 0)
let no = a.all(x => x > 2)
print(if yes: "yes" else: "no", if no: "yes" else: "no")
