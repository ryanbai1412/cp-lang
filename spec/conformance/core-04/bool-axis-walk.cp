// expect: ok, output "2 0 1\n1 0"
// rule: 04.2.27 04.2.31
fn positions<D: Domain>() -> List<Int> = [x.ord for x in D]
print(Bool.count, positions<Bool>())
print([Int(b) for b in Bool.rev])
assert Bool.try_nth(-1) == None and Bool.try_nth(2) == None
