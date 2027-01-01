// expect: ok, output "9 3"
// rule: 05.6.5
var visits = 0
fn key() -> Int:
    visits += 1
    0
var xs = [[[1]]]
xs.at(key()).at(key()).at(key()) += 8
print(xs[0][0][0], visits)
