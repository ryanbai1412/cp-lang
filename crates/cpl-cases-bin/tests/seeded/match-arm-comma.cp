@!multitest

let n: Int = read()
let s: Str = read()

print(s.runs(by: c =>
        match c:
            'L' | 'R' => 0
            'U' | 'D' => 1
            _ => 2
).count())
