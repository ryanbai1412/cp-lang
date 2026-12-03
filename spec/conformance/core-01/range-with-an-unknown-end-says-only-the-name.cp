// expect: E0201
// rule: 01.8.4
// lacks: "E0302"
// A range whose ends are an unknown name is that name's error, not a range of `Int`: the slot
// that wants a range of positions says nothing more.
domain U = 0..5
let u = missing_name // <- here
let rows = (u ?? U.first!)..=(u ?? U.last!)
let k: Range<U> = rows
print(Int(k.first!))
