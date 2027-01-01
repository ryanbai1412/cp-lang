// expect: E0305
// rule: 07.4.5
const first = 0
let a = [1, 1, 2]
for r in a.runs():
    print(r[first]) // <- here
