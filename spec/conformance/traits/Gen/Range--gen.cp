// expect: ok, output "YES"
// engines: next
let r = 3..7
let x = r.gen()
print(yes(x >= 3 and x < 7))
