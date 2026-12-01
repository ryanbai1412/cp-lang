// expect: error E0601
// idiom: R3
fn f(i: Int, j: Int):
    var a = [1, 2]
    swap(mut a[i], mut a[j])
    print(a)
f(0, 1)
