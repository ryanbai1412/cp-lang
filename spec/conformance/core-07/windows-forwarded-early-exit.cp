// expect: ok, output "3 6 1"
// rule: 07.7.9
// End the first consumer early. A second walk and the original list
// both still see the storage held by the producer.
fn inspect(row: List<Int>):
    let walk = row.windows(2)
    for w in walk:
        print(w.sum(), end: " ")
        break
    print(walk.map(w => w.sum()).sum(), row[0])
inspect([1, 2, 1])
