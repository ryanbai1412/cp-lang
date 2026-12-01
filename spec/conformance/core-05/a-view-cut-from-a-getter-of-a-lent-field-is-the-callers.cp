// expect: ok, output "2 10 3"
// rule: 05.5.3
// `get` returns `self.src`, the caller's `a`: the slice cut from it views `a`, not a copy that ends with `cut`.
struct W<S>:
    src: S
fn wrap<S>(s: S) -> lends W<S> = W(src: s)
impl<S: Indexed> W<S>:
    @get fn get(self) -> lends S = self.src
    fn cut(self) -> lends Slice<S> = self.get.drop_last(1)
let a = [10, 20, 30]
let s = wrap(a).cut()
print(s.len, s.nth(0), a.len)
