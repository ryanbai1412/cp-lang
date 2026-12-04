// expect: ok, output "5 elements 1 element"
// engines: next
use std.strings.{DynamicHash}
print(DynamicHash("hello"), DynamicHash("x"))
