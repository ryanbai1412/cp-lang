// expect: ok, output "1"
// rule: 03.4.2
fn run(x: Int) -> Int:
    for i in 0..2:
        if i == 0:
            continue
            let skipped: 0..7 = x
            print(skipped)
        break
        let left: 0..7 = x
        print(left)
    return 1
    if x > 0:
        let after: 0..7 = x
        print(after)
    2
print(run(9))
