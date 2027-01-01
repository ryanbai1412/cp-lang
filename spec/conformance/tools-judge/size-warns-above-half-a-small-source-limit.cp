// expect: ok
// rule: judge.4
// tool: build --judge tiny -o /dev/null
// file: cp.toml "[judge.tiny]\nextends = \"generic\"\nsource_kb = 8\n"
// has: "W0201"
// A judge whose limit is under 32 KB scales the warning with it: above half its `source_kb`, here 4 KB, the build warns (decision 188).
print(1)
