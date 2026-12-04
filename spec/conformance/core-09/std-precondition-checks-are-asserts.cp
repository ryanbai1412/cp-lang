// expect: R0001 (checked)
// rule: 09.3.10 09.4.2
// A check of a library's precondition that is no key test is an ordinary assert: `with
// checks(asserts: off)` removes it, and it traps again outside the block.
use std.raw.{check_range}
with checks(asserts: off):
    check_range(false)
print("ran")
check_range(false) // <- here
