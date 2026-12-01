// expect: ok, output "1 2 0"
// rule: 05.10.18
// A key closure lends its captured heap keys to the sort: no copy per element.
let names = ["c", "a", "b"]
var order = [0, 1, 2]
order.sort(by: i => names[i])
print(order[0], order[1], order[2])
