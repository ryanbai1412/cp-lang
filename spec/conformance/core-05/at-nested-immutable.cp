// expect: E0401
// rule: 05.6.5
let xs = [[1]]
xs.at(0).at(0) = 2 // <- here
