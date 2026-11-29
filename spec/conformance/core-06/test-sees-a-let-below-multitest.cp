// expect: ok, output "5"
// input: "1\n"
// rule: 06.4.17
@!multitest
let k = 5
print(k)

@test
fn sees_k():
    assert k == 5
