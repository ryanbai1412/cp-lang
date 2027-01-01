// expect: E0207
// rule: 11.1.4
// has: "`hidden` is private to `m`"
mod m:
    fn hidden() -> Int = 3
use m.hidden // <- here
