// expect: ok, output "2 1"
// rule: 05.3.3
// A `mut self` method on a field path of `ns[0]`, `!` steps included, used as a value in a
// `let`, is lent that field of the cell: the pop writes the list in place.
struct In:
    var xs: List<Int>

struct N:
    var inner: ?In

fn main():
    var ns = [N(Some(In([1, 2])))]
    let x = ns[0].inner!.xs.pop()
    print(x!, ns[0].inner!.xs.len)

main()
