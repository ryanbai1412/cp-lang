// expect: ok, output "3 4"
// rule: 06.4.17
let n = 4
domain V = 0..n
var a = [0, 0, 0]
for i in 0..3:
    a[i] = i + 1
print(a[2], V.count)

@test
fn sees_the_value_before_the_loop():
    assert a[2] == 0
    assert V.count == 4
