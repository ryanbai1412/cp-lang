// A field's rejected bounds leave a match binding `<error>`, explained by nothing the body says (check.md 4.1 `Said { layer: Items }`).
// owed: K3b
let q_cnt = 3
enum Op:
    Insert(r: Int)
    Delete(id: 1..=q_cnt)
//             ^^^^^^^^^ E0316

for op in [Op.Insert(1)]:
    match op:
        Insert(r) => print(r)
        Delete(id) => print(id)
