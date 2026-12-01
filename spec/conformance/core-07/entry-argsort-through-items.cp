// expect: ok, output "1 2 0"
// rule: R07.9.7
// gap: entries (decision 749) are not implemented yet
let o = [30, 10, 20].items.sorted(by: e => e.val)
print(o[0].key, o[1].key, o[2].key)
