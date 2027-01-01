// expect: E0602
// rule: 05.5.3
fn keep():
    var a = [1, 2, 3]
    var saved = []
    for w in a.windows(2):
        saved.push(w)
    let moved = saved
    a.push(4) // <- here
    print(moved[0].first!)
keep()
