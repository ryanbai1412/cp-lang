// expect: ok, output "70 10 28"
// input: "4\n"
let n: Int = read()
var calls = 0
fn bump() -> Int:
    calls += 1
    calls
fn observed() -> List<Int> = [bump()]
fn pair(x: Int) -> List<Int> = [x, x + 1]
fn quotient(x: Int) -> List<Int> = [1 / x]
fn check(m: Int):
    var total = 0
    for i in 0..m:
        let a = i + 1
        for k in (0..=i).rev, x in pair(a): total += x
    var seen = 0
    for k in (0..m).rev, x in observed(): seen += x
    var changing = 0
    var sum = 0
    for k in (0..m).rev, x in pair(changing):
        sum += x
        changing += 1
    // An unentered walk must never evaluate the division.
    let zero = m - m
    for k in (0..zero).rev, x in quotient(zero): total += x
    print(total, seen, sum)
check(n)
