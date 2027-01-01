// expect: ok
// rule: 08.2.11
// Comparing with None leaves the operand of + open until it defaults to Int.
var w = Window(+)
assert w.all == None
