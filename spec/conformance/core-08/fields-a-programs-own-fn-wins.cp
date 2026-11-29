// expect: ok, output "4\n4"
// rule: 08.2.12
// engines: next
// `fields` is no keyword: a program's own `fn fields` is called.
fn fields(x: Int) -> List<Int> = [x, x]
for f in fields(4): print(f)
