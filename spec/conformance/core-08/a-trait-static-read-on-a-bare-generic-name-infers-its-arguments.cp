// expect: ok, output "7 7 7 7"
// rule: R08.2.5
// `C.zr`, a trait's `@get` static read on a generic struct's bare name, leaves the struct's arguments to inference, as `C(7)` does: in the struct's own body and at the top level.
trait Zr:
    @get fn zr() -> Self
struct C<T>(v: Int):
    fn base() -> C<T> = C.zr
    fn held() -> Int:
        let c: C<T> = C.zr
        c.v
impl<T> Zr for C<T>:
    @get fn zr() -> C<T> = C(7)
let top: C<Str> = C.zr
print(C<Int>.base().v, C<Bool>.held(), top.v, C<Int>.zr.v)
