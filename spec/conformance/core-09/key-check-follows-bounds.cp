// expect: R0101 (checked)
// rule: 09.3.10 09.4.2
// A key check a library makes is a `bounds` check: `with checks(bounds: off)` removes it as it
// removes an index's, and it traps again outside the block.
use std.raw.{check_key}
with checks(bounds: off):
    check_key(false)
print("ran")
check_key(false) // <- here
