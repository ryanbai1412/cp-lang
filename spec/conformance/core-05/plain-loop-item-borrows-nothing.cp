// expect: ok, output "1\n2\n1\n2"
// rule: 05.9.2
// An `Int` item is a copy: rebinding the list it walked on the next turn is no write under a lend.
var k = 0
while k < 2:
    let xs = [1, 2]
    for x in xs: print(x)
    k += 1
