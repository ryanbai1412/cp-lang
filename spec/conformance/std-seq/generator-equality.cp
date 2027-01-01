// expect: ok, output "YES 3\nYES 5\nNO 6\nNO 8\nYES 11"
// rule: 07.4.2
var pulls = 0
fn numbers(n: Int) -> yields Int:
    for i in 0..n:
        pulls += 1
        yield i
print(yes([0, 1, 2] == numbers(3)), pulls)
print(yes(numbers(1000) != [0, 7]), pulls)
print(yes(numbers(1) == [0, 1]), pulls)
print(yes([0] == numbers(1000)), pulls)
print(yes(numbers(3) == [2, 1, 0].rev), pulls)
