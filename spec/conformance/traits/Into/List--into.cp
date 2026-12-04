// expect: ok, output "5 2 2"
// engines: next
// A later pair replaces an earlier one with an equal key.
let m: HashMap<Int, Int> = [(1, 2), (3, 4), (1, 5)].into()
let s: HashSet<Int> = [3, 1, 3].into()
print(m[1], m.len, s.len)
