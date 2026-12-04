// expect: ok, output "YES NO NO"
// engines: next
use std.timetree.{TimeStep}
print(yes(TimeStep.Undo == TimeStep.Undo), yes(TimeStep.Query(1) == TimeStep.Query(2)), yes(TimeStep.Apply(1) == TimeStep.Query(1)))
