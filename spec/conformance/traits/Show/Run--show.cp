// expect: ok, output "[-3 -2 -1 0 1] []"
// engines: next
// A run over `Int` shows as the keys it covers, a negative start among them (R04b.1.5).
print("[{Run<Int>.of(-3, 5)}]", "[{Run<Int>.of(0, 0)}]")
