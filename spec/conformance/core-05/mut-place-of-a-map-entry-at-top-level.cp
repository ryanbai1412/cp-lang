// expect: ok, output "4\n1"
// rule: 05.3.4 07.12.9
// A top-level `let p = mut m[k]` is a top value: `p` names the entry, and its `op=` starts the
// absent key at the default of `V`.
var m: HashMap<Int, Int> = HashMap()
let p = mut m[3]
p += 4
print(m[3])
print(m.len)
