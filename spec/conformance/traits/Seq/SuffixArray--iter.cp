// expect: ok, output "5\n3\n1\n0\n4\n2"
// engines: next
// The suffix starts in rank order: a, ana, anana, banana, na, nana.
for i in SuffixArray.new("banana"): print(i)
