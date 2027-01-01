// expect: ok, output "12"
fn first_ge(self: HashMap<Int, Int>, key: Int) -> Int = key + 10
var h = HashMap<Int, Int>()
print(h.first_ge(2))
