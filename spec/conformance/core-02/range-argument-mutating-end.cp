// expect: E0302
// rule: 04.3.4
var n = 3
var a = Dsu<0..n>()
n = 4
a = Dsu<0..n>() // <- here
print(a.components)
