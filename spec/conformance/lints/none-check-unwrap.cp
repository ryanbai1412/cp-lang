// expect: L0508
fn hit(p: ?Int, v: Int) -> Bool = p != None and v == p! // <- here
print(yes(hit(None, 1)))
