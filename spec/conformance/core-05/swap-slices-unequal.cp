// expect: R0401
// rule: 05.8.2
var a = [1, 2, 3]
swap(mut a[..1], mut a[1..]) // <- here
