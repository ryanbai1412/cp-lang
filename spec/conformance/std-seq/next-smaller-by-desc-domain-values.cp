// expect: ok, output "1 none 3 none"
// rule: std.seq.next_smaller
// `by: desc` works on a sequence of domain values: a generic fn value takes its type from the parameter it fills.
fn opt<T: Show>(o: ?T) -> Str = match o:
    Some(x) => "{x}"
    None => "none"
domain V = 0..10
domain I = 0..4
let a: [I]V = [I] i => V([2, 5, 1, 4][i.ord])
let nx = a.next_smaller(by: desc)
print(opt(nx[I(0)]), opt(nx[I(1)]), opt(nx[I(2)]), opt(nx[I(3)]))
