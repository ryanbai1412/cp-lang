// expect: ok, output "9"
// input: "5\n"
// rule: 05.5.3
// A literal the loop only reads is built once, not once per turn.
fn score(word: Str, i: Int) -> Int:
    if word[i % word.len] == 'l': 3 else: 1

let n: 0..=100000 = read()
var total = 0
for i in 0..n:
    total += score("hello", i)
print(total)
