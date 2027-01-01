// expect: ok, output "7"
// rule: 06.1.3
fn difference((hi:, lo:): (lo: Int, hi: Int)) -> Int = hi - lo
print(difference((lo: 2, hi: 9)))
