// expect: ok, output "3 2 2"
// rule: R07.9.11
// gap: entries (decision 749) are not implemented yet
var vals = [3, 1, 2]
vals.min()! += 1
print(vals[0], vals[1], vals[2])
