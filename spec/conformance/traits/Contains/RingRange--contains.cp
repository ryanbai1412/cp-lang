// expect: ok, output "YES YES NO"
// engines: next
// The run counts the wrap past the last position: `span(2, 2)` holds 2 and 0.
let r = [1, 2, 3].ring.span(2, 2)
print(yes(r.contains(2)), yes(r.contains(0)), yes(r.contains(1)))
