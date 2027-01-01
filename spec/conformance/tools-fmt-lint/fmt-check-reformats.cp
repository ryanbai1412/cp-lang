// expect: exit 1
// rule: fmt.1
// tool: fmt --check
// has: "would be reformatted"
// lacks: "0 would change"
if true:
  print(1)
