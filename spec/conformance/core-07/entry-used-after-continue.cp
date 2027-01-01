// expect: E0602
// rule: R07.9.11
var a = [1, 4]
let best = a.last!
while not a.is_empty:
    print(best)
    a.pop() // <- here
    continue
