// expect: ok, output "8 3"
// rule: 02.4.5
let absent: ?Int = None
let kept = Some(3) ?? (None)
let missing = absent ?? None
print(missing ?? 8, kept!)
