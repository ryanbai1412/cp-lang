// expect: ok, output "3 4 5\n4 5\n1 2 9 5"
// rule: 07.1
// Appended rows belong to the destination. The view keeps its original keys.
let src = [[3], [4], [5]]
let view = src[1..]
var dst = [[1]]
dst.extend([[2]])
dst.extend(view)
dst[2][0] = 9
print(src[0][0], src[1][0], src[2][0])
print(view[1][0], view[2][0])
print(dst[0][0], dst[1][0], dst[2][0], dst[3][0])
