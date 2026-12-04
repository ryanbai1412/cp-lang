// expect: ok, output "10\n7\n4"
// engines: next
// A negative `by` walks down; the end is exclusive.
for x in I128(10)..I128(3) by -3: print(x)
