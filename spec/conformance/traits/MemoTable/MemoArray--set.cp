// expect: ok, output "5 7 9 -1"
// engines: next
use std.domains.{MemoArray}
use std.memo.{MemoTable}
fn keep<T: MemoTable<0..=4, Int>>(mut t: T, k: 0..=4, v: Int) = t.set(k, v)
var a = MemoArray<0..=4, Int>()
keep(mut a, 0, 7)
keep(mut a, 4, 9)
print(a.slots.len, a.slots[0] ?? -1, a.slots[4] ?? -1, a.slots[2] ?? -1)
