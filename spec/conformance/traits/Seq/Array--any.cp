// expect: ok, output "yes no"
// engines: next
domain V = 0..3
let a: [V]Int = [1, 4, 7]
let yes = a.any(x => x > 5)
let no = a.any(x => x < 0)
print(if yes: "yes" else: "no", if no: "yes" else: "no")
