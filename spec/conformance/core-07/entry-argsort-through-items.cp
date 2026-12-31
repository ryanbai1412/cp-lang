// expect: ok, output "1 2 0"
// rule: R07.9.7
// `items` walks `(key, x)` pairs, so an argsort sorts them by value and reads each key.
let o = [30, 10, 20].items.sorted(by: ((_, x)) => x)
print(o[0].0, o[1].0, o[2].0)
