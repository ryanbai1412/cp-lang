// expect: ok, output "2 5 8\n99 11 13"
// rule: 07.1.3 07.2.10
// Replacing the walked list between yields must preserve the rest of
// this walk. A second walk reads the replacement and the fixed binding.
var source = [2, 5, 8]
let tail = [11, 13]
fn values() -> yields Int:
    for x in source: yield x
    for x in tail: yield x

var first: List<Int> = []
for x in values():
    first.push(x)
    source = [99]
    if first.len == 3: break
print(first)
print(values().collect())
