// expect: ok, output "1 1 0"
// engines: next
var groups = Map<Int, Set<Int>>()
groups[2].insert(3)
groups[4].insert(5)
print(groups[2].len, groups[4].len, Set<Int>.default().len)
