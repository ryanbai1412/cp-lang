// expect: E0311
// rule: 06.4.1
// A mapped list's keys are `Int`s, which have no end, so its scan has no dense table to fill.
let xs = [5, 9, 2]
let pre = xs.map(x => x * 2).scan(+) // <- here
print(pre.all)
