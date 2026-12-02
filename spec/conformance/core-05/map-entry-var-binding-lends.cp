// expect: E0403
// rule: 05.3.6 05.3.8 05.7.4
// A map-walk entry is lent, so `var w = v` lends it too: `w` owns nothing to push to.
var m: Map<Int, List<Int>> = Map()
m[1] = [1, 2]
for (k, v) in m:
    var w = v
    w.push(3) // <- here
    print(w, m[k])
