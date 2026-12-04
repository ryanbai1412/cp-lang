// expect: ok, output "5 states"
// engines: next
use std.strings.{KmpAutomaton}
print(KmpAutomaton<Char>("abab"))
