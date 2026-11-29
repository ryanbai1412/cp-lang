// expect: ok, output "-1 20 -1"
// engines: next
use std.domains.{MemoArray}
use std.memo.{MemoTable}
fn keep<T: MemoTable<0..=4, Int>>(mut t: T, k: 0..=4, v: Int) = t.set(k, v)
fn look<T: MemoTable<0..=4, Int>>(t: T, k: 0..=4) -> Int = t.get(k) ?? -1
var a = MemoArray<0..=4, Int>()
let before = look(a, 2)
keep(mut a, 2, 20)
print(before, look(a, 2), look(a, 4))
