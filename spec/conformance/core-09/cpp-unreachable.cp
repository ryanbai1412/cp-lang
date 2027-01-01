// expect: ok, output "7"
// rule: 09.5.4
// An unreachable foreign body does not require a native run.
fn native(x: Int) -> Int = @cpp("return x * x;")
print(7)
