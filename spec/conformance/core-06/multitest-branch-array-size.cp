// expect: ok, output "2 2\n1 1"
// rule: 06.5.1
// input: "3\n2 2 7 8\n1\n2 1 5\n"
// A branch-local length comes from the current case, even across a skipped case.
@!multitest
if read<Int>() == 2:
    let k: 0..=28 = read()
    let lines: [k]Int = read()
    print(k, lines.len)
