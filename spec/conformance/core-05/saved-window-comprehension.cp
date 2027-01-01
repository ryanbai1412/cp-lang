// expect: ok, output "1 3\n4"
// rule: 05.5.3 07.6.2
// A comprehension builds a global temporary through the literal trait.
var a = [1, 2, 3]
let saved = [(value: w, id: 17) for w in a.windows(2)]
print(saved[0].value.first!, saved[1].value.last!)
a.push(4)
print(a.len)
