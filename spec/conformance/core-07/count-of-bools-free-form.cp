// expect: ok, output "2 3"
// rule: 07.9.4
// A generator of tests counts the trues. The free form without a test counts all elements.
let b = [true, false, true]
print(count(x for x in b), count(b))
