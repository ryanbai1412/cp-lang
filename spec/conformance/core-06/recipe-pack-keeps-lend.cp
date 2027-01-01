// expect: E0602
// rule: 06.3.2 05.7.3
// has: "`g` borrows it"
var xs = [7, 8]
let g = chain([1], xs)
xs.push(9) // <- here
print(g)
