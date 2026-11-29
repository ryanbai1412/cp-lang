// expect: ok, output "5 | 12"
// rule: 08.1.13
// `impl Show for Sum<T: Add + Show>` restates the struct's `T: Add`: the impl's fns see one
// `Add` bound, not the struct's and the impl's as two that fit.
struct Sum<T: Add>(a: T, b: T):
    fn total(self) -> T = self.a + self.b
impl Show for Sum<T: Add + Show>:
    fn show(s) = "{s.a + s.b}"
print(Sum(2, 3), "|", Sum(5, 7))
