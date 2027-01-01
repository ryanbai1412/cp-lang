// expect: ok, output "-2 1000 ok x 1"
// rule: 02.6.2
struct Defaults:
    var neg = -2
    scale = 1e3
    label = "ok"
    letter = 'x'
    ready = true
    ratio = 1.5
let d = Defaults()
print(d.neg, d.scale, d.label, d.letter, if d.ready and d.ratio > 1.0: 1 else: 0)
