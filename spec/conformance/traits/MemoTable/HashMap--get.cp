// expect: ok, output "30 -1"
// engines: next
use std.memo.{MemoTable}
fn keep<T: MemoTable<Int, Int>>(mut t: T, k: Int, v: Int) = t.set(k, v)
fn look<T: MemoTable<Int, Int>>(t: T, k: Int) -> Int = t.get(k) ?? -1
var m = HashMap<Int, Int>()
keep(mut m, 3, 30)
print(look(m, 3), look(m, 5))
