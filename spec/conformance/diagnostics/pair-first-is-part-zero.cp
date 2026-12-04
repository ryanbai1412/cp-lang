// expect: E0203
// has: "the parts of this tuple are `.0` to `.1`"
// C++'s `pair.first` is a tuple's `.0`: a tuple numbers its parts (R02.5.1).
let p = (1, 2)
print(p.second)  // <- here
