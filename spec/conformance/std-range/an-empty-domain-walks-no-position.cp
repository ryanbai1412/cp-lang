// expect: ok, output "0 0 0\nend\n"
// rule: 04.4.8
// A domain with no positions walks none: `for v in E` runs no body, and its `all`, its pieces and a closed range of none are empty.
domain E = 0..0
for v in E: print("never", Int(v))
print(E.count, E.all.len, List(E).len)
print("end")
