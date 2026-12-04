// S34: Python's `n, m = map(int, input().split())`, one diagnostic at the read; the names stay
// unbound, so a use says so (habit row tuple_assign).
fn main():
    n, m = map(int, input().split())
//         ^^^^^^^^^^^^^^^^^^^^^^^^^ E0107
    k, s, t = map(long long, input().split())
//            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ E0107
    print(n + 1)
//        ^ E0201

main()
