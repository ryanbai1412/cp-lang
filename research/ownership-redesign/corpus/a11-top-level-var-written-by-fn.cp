// expect: ok
// idiom: A11
var cnt = 0
fn bump(): cnt += 1
bump()
bump()
print(cnt)
