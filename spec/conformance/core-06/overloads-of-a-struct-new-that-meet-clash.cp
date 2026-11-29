// expect: E0702
// rule: 06.1.6
// A struct's `new` overloads follow the rule of free fns: two that one call could take clash.
struct Box(v: Int):
    pub fn new(v: Int) -> Box = Box(v)
    pub fn new(v: Int, w: Int = 0) -> Box = Box(v + w) // <- here
print(Box(1).v)
