// expect: ok, output "1 1 7"
// rule: R07.9.9 R06.4.12
// gap: entries (decision 749) are not implemented yet
let es = [(to: 3, w: 5), (to: 1, w: 9)]
let best = es.max(by: e => e.w)!
print(best.to, best.key, [4, 6].max()! + 1)
