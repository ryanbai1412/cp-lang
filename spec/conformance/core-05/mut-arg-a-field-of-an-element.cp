// expect: ok, output "2 1 | 0 3"
// rule: 05.3.3
// `mut a[i].f` lends the field of the cell `a[i]`, in a list or an array, as `mut a[i]` does.
struct G:
    var ends: List<Int>
fn add(mut xs: List<Int>, x: Int): xs.push(x)
var gs = [G(List<Int>()), G(List<Int>())].collect()
add(mut gs[0].ends, 4)
add(mut gs[0].ends, 5)
add(mut gs[1].ends, 6)
domain D = 0..2
var hs: [D]G = [G(List<Int>()), G([1, 2].collect())]
add(mut hs[D(1)].ends, 3)
print(gs[0].ends.len, gs[1].ends.len, "|", hs[D(0)].ends.len, hs[D(1)].ends.len)
