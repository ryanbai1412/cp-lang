// expect: ok, output "1 9"
// rule: 08.1.9
// `max` and `min` meet `Folds` through the blanket impl over their own `FromOp` impls, so a bare
// one stays its own item and an empty fold over `1..=9` is its ends, not `Int`'s.
let e: List<1..=9> = []
print(e.fold(max), e.fold(min))
