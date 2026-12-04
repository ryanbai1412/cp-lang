// S32: C++'s `string::npos`, one diagnostic at the path, read as a missing value, so the
// comparison and its operands keep their facts (habit row cpp_npos).
fn main(s: Str):
    let at = s.find(c => c == 'b')
    if at != std::string::npos: print(1)
//           ^^^^^^^^^^^^^^^^^ E0503
//     ^^ resolves local at
    print(at != string::npos and s.len > 0)
//              ^^^^^^^^^^^^ E0503
//                               ^ resolves param s

main("abc")
