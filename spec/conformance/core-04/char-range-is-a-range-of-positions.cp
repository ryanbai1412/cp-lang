// expect: ok, output "a\nb\nc\nx\ny\nz\n2"
// rule: 04.2.31
// `Char` implements `Index`, so `'a'..'d'` is a `Range<Char>` of its positions, as a domain's range is.
for c in 'a'..'d': print(c)
for c in 'x'..='z': print(c)
let r = 'a'..'c'
print(r.len)
