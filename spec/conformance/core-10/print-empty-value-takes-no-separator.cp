// expect: ok, output "6 0\n5\n1\n0\n7,8\na b\n\n1\n\n2"
// rule: 10.3.9
let e: List<Int> = []
print(6, e, 0)
print(e, 5)
print(1, e, e)
print(e.len, e)
print(e, 7, e, 8, sep: ",")
print("a", "", "b")
print(e, e)
print([[1], e, [2]])
