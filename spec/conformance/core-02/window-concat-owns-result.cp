// expect: ok, output "bc! !bc bcbc\n2 3 8 2 3"
// rule: 02.3.3 07.4.17
let s = "abcd"
let part = s[1..3]
print(part + "!", "!" + part, part + part)
var xs = [1, 2, 3]
let middle = xs[1..]
let joined = middle + [8] + middle
xs[1] = 0
print(joined)
