// expect: ok, output "4"
// rule: R07.9.11
var a = [1, 4, 9]
while not a.is_empty:
    let best = a.last!
    if best == 9:
        a.pop()
        continue
    if best == 1:
        a.pop()
        break
    print(best)
    a.pop()
