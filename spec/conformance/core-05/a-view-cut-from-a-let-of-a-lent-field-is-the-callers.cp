// expect: ok, output "2 10 3"
// rule: 05.5.3
// `let s = self.src` names the caller's `a`: the slice cut from it views `a`, not a copy that ends with `cut`.
struct W<S>:
    src: S
fn wrap<S>(s: S) -> lends W<S> = W(src: s)
impl<S: Indexed> W<S>:
    fn cut(self) -> lends Slice<S>:
        let s = self.src
        s.drop_last(1)
let a = [10, 20, 30]
let s = wrap(a).cut()
print(s.len, s.nth(0), a.len)
