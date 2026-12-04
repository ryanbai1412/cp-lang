// S33: Python's `"{} {}".format(a, b)`, one diagnostic at the string, and the call's
// arguments keep their facts (habit row python_format).
fn main(a: Int, x: F64):
    print("{} {}".format(a, x))
//        ^^^^^^^ E0103
//                       ^ resolves param a
//                          ^ resolves param x

main(1, 2.0)
