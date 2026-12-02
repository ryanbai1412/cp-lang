// expect: ok, output "4"
// rule: 05.10.15
// `move` is a contextual word: a binding may still be called `move`.
let move = 3
let h = (move: Int) => move + 1
print(h(move))
