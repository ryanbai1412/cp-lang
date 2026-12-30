// expect: ok, output "1 2 3 4 5 6\n1 2 3 4 5 6 7"
// rule: std.seq.chain
// `chain` takes any tuple of sequences through `Seqs`: std.seq names `Tuple5` and `Tuple6` itself, so five or six sequences chain like two.
print(chain([1], [2], [3], [4], [5, 6]).collect())
print(chain([1], [2], [3], [4], [5], [6, 7]).collect())
