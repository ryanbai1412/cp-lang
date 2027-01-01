// expect: E0310
// rule: 07.11.1
// has: "no `fn sorted` takes `desc:`"
let xs = [3, 1, 2]
print(xs.sorted(desc: true)) // <- here
