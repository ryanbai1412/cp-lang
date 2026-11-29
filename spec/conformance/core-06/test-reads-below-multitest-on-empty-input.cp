// expect: ok, output "4"
// rule: 06.4.17
// input: "4\n"
@!multitest(until_eof)
let x = read<Int>()
print(x)

@test
fn reads_the_input_ended():
    assert x == 4
