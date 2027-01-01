// expect: E0302
// rule: 04.4.24
fn change(mut xs: List<0..100>):
    xs[0] = 90
var small: List<0..50> = [3]
change(mut small) // <- here
print(small)
