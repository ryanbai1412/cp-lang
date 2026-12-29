// expect: E0201
// rule: diagnostics
// lacks: "domain"
// A domain bound from a value in error was said at that value: neither the binding nor a
// later use of its domain says more.
let (domain C, comp) = scc(nope) // <- here
var rep: [C]?Int = None
print(rep, comp)
