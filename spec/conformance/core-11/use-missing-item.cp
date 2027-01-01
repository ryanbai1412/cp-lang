// expect: E0201
// rule: 11.2.1
// has: "module `m` has no public name `missing`"
mod m:
    pub fn visible() -> Int = 3
use m.{visible, missing} // <- here
print(visible())
