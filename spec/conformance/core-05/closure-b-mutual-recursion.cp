// expect: ok, output "1"
// rule: 05.10.6
fn parity(n: Int) -> Int:
    fn ev(k: Int) -> Bool:
        if k == 0:
            return true
        od(k - 1)
    fn od(k: Int) -> Bool:
        if k == 0:
            return false
        ev(k - 1)
    if ev(n):
        return 0
    1
print(parity(7))
