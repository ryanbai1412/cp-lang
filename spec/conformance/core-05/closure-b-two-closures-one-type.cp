// expect: ok, output "5 6"
// rule: 05.10.17
// gap: closure-set enums (decision 769) are not implemented yet
fn pick(c: Bool, a: Int) -> (Int -> Int):
    if c:
        return move x => x + a
    move x => x * a
print(pick(true, 3)(2), pick(false, 3)(2))
