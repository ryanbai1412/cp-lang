// expect: ok, output "YES NO"
// engines: next
// A step copies by value.
use std.timetree.{TimeStep}
let s = TimeStep.Apply(3)
let t = s.clone()
print(yes(t == TimeStep.Apply(3)), yes(t == TimeStep.Apply(4)))
