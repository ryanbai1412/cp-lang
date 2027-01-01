// expect: ok, output "1 0 0 1 0 0 3"
// rule: 01.6.4
// A strict improvement updates the same cell whose old value was compared.
fn update():
    var a = [5, 8, 3]
    let high = if a[0] max= a[1]: 1 else: 0
    let equal = if a[0] max= 8: 1 else: 0
    let less = if a[0] max= 7: 1 else: 0
    let low = if a[0] min= a[2]: 1 else: 0
    let tie = if a[0] min= 3: 1 else: 0
    let more = if a[0] min= 4: 1 else: 0
    print(high, equal, less, low, tie, more, a[0])

update()
