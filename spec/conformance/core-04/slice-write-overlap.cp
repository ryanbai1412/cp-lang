// expect: E0601
// rule: 05.8.2
var a = [1, 2, 3]
a[1..] = a[..2] // <- here
