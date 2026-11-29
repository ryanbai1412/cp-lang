// expect: ok, output "1 31"
// engines: next
use std.memo.{MemoTable}
fn keep<T: MemoTable<Int, Int>>(mut t: T, k: Int, v: Int) = t.set(k, v)
var m = HashMap<Int, Int>()
keep(mut m, 3, 30)
keep(mut m, 3, 31)
print(m.len, m.get(3) ?? -1)
