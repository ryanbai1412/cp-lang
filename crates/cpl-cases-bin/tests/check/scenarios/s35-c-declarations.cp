// S35: C's `string w; cin >> w;` and `int n;`, one diagnostic at each declaration; the names
// stay unbound, so a use says so (habit row c_decl_error).
fn main():
    string w; cin >> w;
//  ^^^^^^^^^ E0503
    int n;
//  ^^^^^^ E0503
    print(w)
//        ^ E0201

main()
