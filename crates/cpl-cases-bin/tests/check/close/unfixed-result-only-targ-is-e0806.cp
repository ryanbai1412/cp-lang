// close, said: a result-only type argument nothing fixes is one E0806 at its call (R01.3.4).
fn make<T>() -> List<T>:
    []
fn main():
    let xs = make()
//           ^^^^^^ E0806
    print(len(xs))
main()
