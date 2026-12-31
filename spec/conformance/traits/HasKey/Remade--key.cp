// expect: ok, output "2"
// engines: next
print([5, 9, 2].map(x => -x).max()!.key)
