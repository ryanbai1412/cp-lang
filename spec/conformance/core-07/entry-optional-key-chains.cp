// expect: ok, output "-1 1"
// rule: R07.9.8
// gap: entries (decision 749) are not implemented yet
let e: List<Int> = []
print(e.max()?.key ?? -1, [4, 8].max()?.key ?? -1)
