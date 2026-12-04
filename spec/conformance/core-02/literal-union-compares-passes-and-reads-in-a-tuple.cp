// expect: ok, output "+ 3\n- 4\n2 -1"
// input: "+ 3\n- 4\n"
// rule: 02.2.2
// A literal where a literal union is expected is that value: an argument, an `==` side, a
// pattern; a tuple read takes the union's token like any other part.
fn sign(c: '+' | '-') -> Int = if c == '+': 1 else: -1
var total = 0
for _ in 0..2:
    let (op, v): ('+' | '-', Int) = read()
    print(op, v)
    total += sign(op) * v
print(-total * 2, sign('-'))
