// expect: ok, output "5"
// rule: 06.4.17
// A test runs a top-level `var` line, but not the statement that later writes it.
var total = 2
total += 3
print(total)

@test
fn sees_the_var_as_declared():
    assert total == 2
