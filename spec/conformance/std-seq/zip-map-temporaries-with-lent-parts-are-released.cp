// expect: ok, output "9"
// rule: 07.6.4
let a = [4, 5, 6]
print(zip(a, [1, 2, 3]).map((x, y) => x - y).sum())
