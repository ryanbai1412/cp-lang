// expect: ok, output "7"
// rule: 05.10.1
fn f(xs: List<Int>, k: Int) -> List<Int> = xs.map(x => x + k).collect()
print(f([2], 5))
