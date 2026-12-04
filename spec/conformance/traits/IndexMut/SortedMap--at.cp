// expect: ok, output "5 3 2"
// engines: next
// An absent key starts at `V.default()`, so `m[k] += 1` counts.
var m: SortedMap<Str, Int> = SortedMap()
m["b"] += 2
m["b"] += 1
m["a"] += 5
print(m["a"], m["b"], m.len)
