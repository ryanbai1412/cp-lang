// expect: E0806
// has: "cannot infer the result type of `all`"
// has: "annotate the result type"
// lacks: "M.Fold"
var w = Window(+)
assert w.all == None // <- here
