// expect: ok, output "2 0\n3 1\n5 0"
// engines: next
// Every maximal run with its value.
var m = IntervalMap<0..10, Int>(0)
m.assign(2..5, 1)
for p in m: print(p.range.len, p.val)
