// expect: ok, output "3"
// rule: 08.2.11
// `min` given to a type parameter nothing else fixes takes `Int` parameters, so `Window(min)` is one window, not two impls to choose from (decision 592).
domain V = 0..3
var ends = [V] _ => Window(min)
print(V.count)
