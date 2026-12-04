// expect: ok, output "8"
// rule: 02.6.3
// A `new` taking one positional argument is the form `Tag(x)` calls, even where an
// `impl Into<Tag>` would convert `x`.
struct Tag:
    v: Int
    pub fn new(x: Int) -> Tag = Tag(v: x * 2)
impl Into<Tag> for Int:
    fn into(self) -> Tag = Tag.new(self + 100)
print(Tag(4).v)
