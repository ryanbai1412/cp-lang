// expect: ok, output "10 1\n7 0"
// engines: next
var counts: List<Counter<Str>> = [Counter(init: 7)]
counts[0]["a"] = 10
print(counts[0]["a"], counts[0].len)
counts[0]["a"] -= 3
print(counts[0]["a"], counts[0].len)
