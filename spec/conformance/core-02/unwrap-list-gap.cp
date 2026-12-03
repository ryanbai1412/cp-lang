// expect: R0301
// rule: 02.4.8
let xs: List<?Int> = [Some(1), None, Some(3)]
print(xs!)  // <- here
