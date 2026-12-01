// expect: E0603
// rule: 05.10.2
var fs: List<() -> Int> = []
for row in [[1], [2]]:
    fs.push(() => row.len) // <- here
