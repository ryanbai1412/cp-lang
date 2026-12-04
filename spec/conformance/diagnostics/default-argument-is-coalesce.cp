// expect: E0303
// has: "a default for a missing key is given with `??`: `m.get(1) ?? 0`"
// Python's `d.get(k, default)`: a fn whose result is optional takes its default with `??` (R06.1.5).
let m: Map<Int, Int> = Map()
print(m.get(1, 0))  // <- here
