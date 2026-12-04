// expect: ok, output "2147483650"
// engines: next
use std.strings.{HashVal}
print(HashVal(1, 2).hash_token)
