// expect: ok, output "2 4"
// engines: next
// `count(p)`: how many elements satisfy `p`; with no `p`, every element.
domain V = 0..4
let a: [V]Int = [1, 2, 3, 4]
print(a.count(x => x % 2 == 0), a.count())
