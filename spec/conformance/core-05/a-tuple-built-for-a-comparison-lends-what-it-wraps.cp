// expect: ok, output "true 2"
// rule: 05.7.11
// A tuple built only as an operand of `==` lends `r` for the comparison, so `r` is still usable
// later in the same tuple and after it.
let r = [1, 2]
let t = (2, [1, 2], 2)
print(t == (2, r, r.len), r.len)
