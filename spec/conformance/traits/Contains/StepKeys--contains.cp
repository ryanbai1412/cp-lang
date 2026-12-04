// expect: ok, output "YES NO YES"
// engines: next
let ks = [10, 20, 30, 40, 50].step(2).keys
print(yes(4 in ks), yes(1 in ks), yes(ks.contains(0)))
