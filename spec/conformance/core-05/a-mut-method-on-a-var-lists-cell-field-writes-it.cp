// expect: ok, output "3 none"
// rule: 05.6.3
// A `mut self` method on a field of `ns[0]` writes that field of the cell in place.
struct N:
    var key: ?Int

var ns = [N(Some(3))]
let k = ns[0].key.take()
print(k!, if ns[0].key == None: "none" else: "some")
