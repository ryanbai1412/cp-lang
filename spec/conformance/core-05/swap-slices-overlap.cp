// expect: E0601
// rule: 05.8.2
var a = [1, 2, 3]
swap(mut a[..2], mut a[1..]) // <- here
