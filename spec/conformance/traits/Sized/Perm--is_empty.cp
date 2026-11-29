// expect: ok, output "YES NO"
// engines: next
domain V = 0..3
domain E = 0..0
let a: [V]V = [2, 0, 1]
let e: [E]E = []
print(yes(Perm(e).is_empty), yes(Perm(a).is_empty))
