// expect: ok, output "7"
// rule: 06.4.17
// input: "7\n"
let n = read<Int>()
print(n)

@test
fn reads_the_input_ended():
    assert n == 7
