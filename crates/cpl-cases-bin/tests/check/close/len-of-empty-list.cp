// owed: K3b (the item's error is Unobserved, which a cause-less error cannot show)
// close, unobserved: nothing reads the empty list's item type, so it closes silently
// (check.md 4.2; ruling pending in plan/QUESTIONS.md).
fn main():
    let n = len([])
//          ^^^^^^^ Int
    print(n)
main()
