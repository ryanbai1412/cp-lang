// expect: E0302
// rule: 04.3.4
let n = 3
var a: Dsu<0..n> = Dsu<0..=n>() // <- here
print(a.components)
