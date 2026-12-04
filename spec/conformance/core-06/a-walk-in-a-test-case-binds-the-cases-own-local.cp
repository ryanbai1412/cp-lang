// expect: ok, output "1\n3\n2\n5\n4"
// rule: 06.5.1
// input: "2\n3\n5\n"
// A walk in a test case binds a local of each case, apart from the code above the cases.
print(1)
@!multitest
let n: Int = read()
let xs = [n, n - 1]
for x in xs:
    print(x)
