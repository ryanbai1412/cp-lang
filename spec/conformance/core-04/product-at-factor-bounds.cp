// expect: ok, output "5 YES YES\n11 YES\n23 YES"
// rule: 04.2.10
domain R = 2..4
domain C = 5..8
domain P = (R, C)
domain Q = (R, C, R)
domain T = (R, C, R, R)
let last = (3, 7)
print(P.at(last)!.ord, yes(P.at((1, 7)) == None), yes(P.at((3, 8)) == None))
print(Q.at((3, 7, 3))!.ord, yes(Q.at((3, 7, 4)) == None))
print(T.at((3, 7, 3, 3))!.ord, yes(T.at((3, 7, 3, 1)) == None))
