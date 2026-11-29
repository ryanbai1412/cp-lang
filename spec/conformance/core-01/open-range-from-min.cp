// expect: ok, output "1 1 1"
// rule: 01.8.4
// `Int.MIN..` spans every `Int` but its greatest.
let m = Int.MIN..
print(if m.first! == Int.MIN: 1 else: 0, if m.contains(0): 1 else: 0, m.nth(1) - Int.MIN)
