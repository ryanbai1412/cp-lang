//! Library tests of release 1 (cli.md 10.4): each names the spec row it covers.
use crate::{read, report, Args, Command, Exit, Invocation, Report};
use cpl_json::Value;
use std::path::{Path, PathBuf};

// Exercise the CLI with the same allocator as the cpl binary.
#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cpl-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn args(argv: &[&str]) -> Args {
    let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
    match Args::parse(&argv) {
        Ok(Invocation::Report(a)) => *a,
        other => panic!("{argv:?} parsed as {other:?}"),
    }
}

fn cpl(argv: &[&str], stdin: &str) -> Report {
    let mut a = args(argv);
    let (ws, cache) = read(&mut a, &mut stdin.as_bytes());
    let result = report(&a, &ws.snapshot());
    cache.store_once(&ws);
    result
}

fn keys(v: &Value) -> Vec<&str> {
    match v {
        Value::Object(m) => m.keys().map(String::as_str).collect(),
        _ => panic!("not an object: {v:?}"),
    }
}

fn file(d: &Path, name: &str, text: &[u8]) -> String {
    let p = d.join(name);
    std::fs::write(&p, text).unwrap();
    p.display().to_string()
}

#[test]
fn usage_errors_name_the_command_rcli_1() {
    let parse =
        |argv: &[&str]| Args::parse(&argv.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let e = parse(&["check", "--loud", "a.cp"]).unwrap_err();
    assert_eq!(e.to_string(), "cpl: `check` has no option `--loud`; `cpl check --help` lists them\nusage: cpl check [--json] FILE...\n");
    assert!(parse(&[]).is_err());
    assert!(parse(&["frobnicate"]).is_err());
    assert!(parse(&["run"]).is_err());
    assert!(parse(&["run", "--checks", "all", "a.cp"]).is_err());
    assert!(parse(&["run", "--steps", "10", "--release", "a.cp"]).is_err());
    assert!(parse(&["build", "-o"]).is_err());
    assert!(parse(&["build", "a.cp", "--checks"]).is_err());
    assert!(parse(&["build", "a.cp", "--checks", "some"]).is_err());
    assert!(parse(&["build", "a.cp", "--checks", "none", "--checks", "all"]).is_err());
    assert!(parse(&["build", "a.cp", "--judge"]).is_err());
    assert!(parse(&["build", "--judge", "a", "--judge", "b", "a.cp"]).is_err());
    assert!(parse(&["build", "a.cp", "-o", "-", "--json"]).is_err());
    assert!(parse(&["build", "a.cp", "b.cp"]).is_err());
    assert!(parse(&["run", "a", "b", "c"]).is_err());
    assert!(parse(&["check"]).is_err());
    assert!(parse(&["run", "--steps", "x", "a.cp"]).is_err());
    assert!(parse(&["run", "--grader"]).is_err());
    assert!(parse(&["run", "--grader", "a.cpp", "--grader", "b.cpp", "a.cp"]).is_err());
    assert!(matches!(parse(&["lsp", "--stdio"]), Ok(Invocation::Lsp)));
    assert!(args(&["check", "--format", "json", "a.cp"]).json);
    assert_eq!(args(&["run", "--help"]).command, Command::Help);
}

#[test]
fn help_lists_every_command_with_the_spec_keys_rcli_2() {
    let r = cpl(&["--help", "--json"], "");
    assert_eq!(keys(r.json()), ["commands", "version"]);
    let Value::Array(cs) = r.json().get("commands").unwrap() else {
        panic!()
    };
    let names: Vec<_> = cs
        .iter()
        .map(|c| c.get("name").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "check", "lint", "fix", "migrate", "run", "stress", "judge", "build", "fmt", "doc",
            "lsp"
        ]
    );
    for c in cs {
        assert_eq!(keys(c), ["help", "json", "name", "summary", "usage"]);
        let name = c.get("name").unwrap().as_str().unwrap();
        let _ = args(&[name, "--help"]);
    }
}

#[test]
fn check_reports_errors_and_unreadable_files_rcli_2() {
    let d = dir("check");
    let ok = file(&d, "ok.cp", b"print(1)\n");
    let bad = file(&d, "bad.cp", b"print(\"x)\n");
    let utf = file(&d, "utf.cp", b"\xff\xfe");
    let empty = file(&d, "empty.cp", b"");
    let missing = d.join("none.cp").display().to_string();
    let folder = d.display().to_string();
    assert_eq!(cpl(&["check", &ok, &empty], "").exit(), Exit::Ok);
    let r = cpl(&["check", "--json", &ok, &bad, &utf, &missing, &folder], "");
    assert_eq!(r.exit(), Exit::Errors);
    assert_eq!(keys(r.json()), ["files", "view"]);
    let Value::Array(files) = r.json().get("files").unwrap() else {
        panic!()
    };
    let oks: Vec<_> = files.iter().map(|f| f.get("ok").unwrap().clone()).collect();
    assert_eq!(
        oks,
        [
            true.into(),
            false.into(),
            false.into(),
            false.into(),
            false.into()
        ]
    );
    assert_eq!(keys(&files[1]), ["diagnostics", "error", "ok", "path"]);
    assert_eq!(
        files[2].get("error").unwrap().as_str(),
        Some("not UTF-8 text (byte 0)")
    );
    assert_eq!(
        files[4].get("error").unwrap().as_str(),
        Some("is a folder, not a file")
    );
    let text = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(text.contains("error[E0003]"), "{text}");
}

#[test]
fn a_fn_reads_a_global_typed_by_a_top_level_range() {
    let d = dir("top-range");
    let src = b"let n = read<Int>()\nvar xs = List(read<[n]1..=n>())\n\nfn push(x: Int):\n    xs.push(x)\n\npush(read())\nprint(xs)\n";
    let prog = file(&d, "a.cp", src);
    assert_eq!(cpl(&["check", &prog], "").exit(), Exit::Ok);
    let r = cpl(&["run", &prog], "2\n1 2\n1\n");
    assert_eq!((r.exit(), r.text()), (Exit::Ok, &b"1 2 1\n"[..]));
    let r = cpl(&["run", &prog], "2\n1 2\n5\n");
    assert_eq!(r.exit(), Exit::ProgramFailed);
    let stderr = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(stderr.contains("R0201"), "{stderr}");
}

#[test]
fn judge_checks_each_case_against_its_own_output() {
    let d = dir("judge");
    let src = file(
        &d,
        "main.cp",
        b"@check\nfn ok() -> Bool = read<Int>() == read_output<Int>()\n@!multitest\nprint(0)\n",
    );
    let test = file(&d, "test", b"2 4 9");
    let run = |output: &str| {
        let candidate = file(&d, "output", output.as_bytes());
        cpl(&["judge", "--json", &src, &test, &candidate], "")
    };
    let accepted = run("4 9");
    assert_eq!(accepted.exit(), Exit::Ok, "{accepted:?}");
    assert!(accepted.json().get("reason").unwrap().is_null());
    for candidate in ["4 8", "4"] {
        let rejected = run(candidate);
        assert_eq!(rejected.exit(), Exit::ProgramFailed, "{rejected:?}");
        assert!(!rejected.json().get("diagnostic").unwrap().is_null());
    }
}

#[test]
fn run_of_a_grader_program_needs_the_grader() {
    let d = dir("grader");
    let prog = file(
        &d,
        "solve.cp",
        b"extern fn compare(a: Int, b: Int) -> Int\n@grader\nfn solve(n: Int) -> Int = compare(1, n)\n",
    );
    let r = cpl(&["run", &prog], "");
    assert_eq!(r.exit(), Exit::Usage, "{r:?}");
    let stderr = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(stderr.contains("--grader grader.cpp"), "{stderr}");
    let named = cpl(&["run", "--grader", "judge.cpp", &prog], "");
    assert_ne!(named.exit(), Exit::Usage, "{named:?}");
    file(&d, "grader.cpp", b"int main() {}\n");
    assert_ne!(cpl(&["run", &prog], "").exit(), Exit::Usage);
    let plain = file(&d, "plain.cp", b"print(1)\n");
    assert_eq!(cpl(&["run", &plain], "").exit(), Exit::Ok);
}

#[test]
fn run_exit_codes_follow_the_outcome_table() {
    let d = dir("run");
    let echo = file(&d, "echo.cp", b"print(read_line())\n");
    let input = file(&d, "in.txt", b"hello\n");
    let r = cpl(&["run", &echo, &input], "");
    assert_eq!((r.exit(), r.text()), (Exit::Ok, &b"hello\n"[..]));
    assert_eq!(cpl(&["run", &echo], "from stdin\n").text(), b"from stdin\n");
    let trap = file(&d, "trap.cp", b"let xs = [1, 2]\nprint(xs[5])\n");
    let r = cpl(&["run", "--json", &trap], "");
    assert_eq!(r.exit(), Exit::ProgramFailed);
    assert_eq!(
        keys(r.json()),
        [
            "error",
            "stderr",
            "stdout",
            "step_count",
            "time_ms",
            "truncated",
            "view"
        ]
    );
    let stderr = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(stderr.lines().any(|l| l.starts_with("error[R")), "{stderr}");
    let spin = file(&d, "spin.cp", b"var i = 0\nwhile true:\n    i += 1\n");
    assert_eq!(
        cpl(&["run", "--steps", "1000", &spin], "").exit(),
        Exit::ProgramFailed
    );
    // A run that would end within one slice of the engine still stops at its limit, exactly.
    let short = file(
        &d,
        "short.cp",
        b"var i = 0\nwhile i < 10000:\n    i += 1\nprint(i)\n",
    );
    let r = cpl(&["run", "--json", "--steps", "100", &short], "");
    assert_eq!(r.exit(), Exit::ProgramFailed);
    assert_eq!(
        r.json().get("step_count").and_then(|v| v.as_u64()),
        Some(100)
    );
    let stderr = String::from_utf8_lossy(r.stderr()).into_owned();
    assert!(
        stderr.contains("the run reached its limit of 100 steps"),
        "{stderr}"
    );
    assert_eq!(cpl(&["run", &short], "").exit(), Exit::Ok);
    let bad = file(&d, "bad.cp", b"print(\n");
    assert_eq!(cpl(&["run", &bad], "").exit(), Exit::Errors);
    let missing = d.join("none.txt").display().to_string();
    assert_eq!(cpl(&["run", &echo, &missing], "").exit(), Exit::Errors);
}

#[test]
fn fmt_checks_writes_and_leaves_broken_files_alone() {
    let d = dir("fmt");
    let messy = file(&d, "messy.cp", b"let  x =1\nprint( x )\n");
    let bad = file(&d, "bad.cp", b"print(\"x)\n");
    let r = cpl(&["fmt", "--check", &messy], "");
    assert_eq!((r.exit(), r.writes().len()), (Exit::Errors, 0));
    let r = cpl(&["fmt", &d.display().to_string()], "");
    assert_eq!(r.exit(), Exit::Errors, "bad.cp does not lex");
    assert_eq!(r.writes().len(), 1);
    assert_eq!(r.writes()[0].0, messy);
    assert!(!r.writes().iter().any(|(p, _)| *p == bad));
    let r = cpl(&["fmt", "-"], "let  y =2\n");
    assert_eq!((r.exit(), r.text()), (Exit::Ok, &b"let y = 2\n"[..]));
}

#[test]
fn reports_are_deterministic() {
    let d = dir("det");
    let bad = file(&d, "bad.cp", b"let x: Int = \"s\"\nprint(y)\n");
    let a = cpl(&["check", "--json", &bad], "");
    let b = cpl(&["check", "--json", &bad], "");
    assert_eq!(cpl_json::to_string(a.json()), cpl_json::to_string(b.json()));
}

fn modules(r: &Report) -> &[Value] {
    match r.json().get("modules") {
        Some(Value::Array(ms)) => ms,
        other => panic!("no modules: {other:?}"),
    }
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no {key} in {v:?}"))
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    match v.get(key) {
        Some(Value::Array(a)) => a,
        other => panic!("no {key}: {other:?}"),
    }
}

#[test]
fn doc_std_documents_the_builtin_types_like_a_module() {
    let r = cpl(&["doc", "--format", "json", "std"], "");
    let builtin = &modules(&r)[0];
    assert!(!text(builtin, "prose").is_empty());
    assert!(!list(builtin, "examples").is_empty());
    let items = list(builtin, "items");
    let start = list(builtin, "start");
    assert!((3..=5).contains(&start.len()), "{start:?}");
    for s in start {
        let s = s.as_str().unwrap();
        assert!(
            items.iter().any(|i| text(i, "name") == s),
            "start names {s}"
        );
    }
    for i in items {
        assert!(
            !text(i, "summary").is_empty(),
            "{} has no summary",
            text(i, "name")
        );
        assert!(
            !list(i, "examples").is_empty(),
            "{} has no example",
            text(i, "name")
        );
    }
}

#[test]
fn doc_std_lists_every_module_with_the_spec_keys_rcli_doc() {
    let r = cpl(&["doc", "--format", "json", "std"], "");
    assert_eq!(r.exit(), Exit::Ok);
    let ms = modules(&r);
    assert_eq!(text(&ms[0], "name"), "builtin");
    let seq = ms
        .iter()
        .find(|m| text(m, "name") == "seq")
        .expect("std.seq");
    assert_eq!(
        keys(seq),
        ["doc", "examples", "items", "links", "name", "path", "prose", "start"]
    );
    assert_eq!(text(seq, "path"), "std/seq.cp");
    let methods = list(seq, "items")
        .iter()
        .find(|i| text(i, "name") == "Seq")
        .unwrap();
    // sum is named directly, mean is in scope through the Seq trait.
    for name in ["sum", "mean"] {
        let method = list(methods, "members")
            .iter()
            .find(|m| text(m, "name") == name)
            .unwrap();
        assert_eq!(method.get("free_form"), Some(&Value::Bool(true)), "{name}");
        assert_eq!(method.get("prelude"), Some(&Value::Bool(true)), "{name}");
    }
    let show = ms.iter().find(|m| text(m, "name") == "show").unwrap();
    let print = list(show, "items")
        .iter()
        .find(|i| text(i, "name") == "print")
        .unwrap();
    assert_eq!(print.get("prelude"), Some(&Value::Bool(true)));
    assert_eq!(print.get("free_form"), Some(&Value::Bool(false)));
    for m in ms {
        let prose = text(m, "prose");
        assert!(!prose.contains("example:"), "{}: {prose}", text(m, "name"));
    }
    let item = list(seq, "items")
        .iter()
        .find(|i| text(i, "name") == "bsearch")
        .unwrap();
    let want = [
        "aliases",
        "arguments",
        "bounds",
        "card",
        "definition",
        "doc",
        "examples",
        "facts",
        "free_form",
        "getter",
        "gives",
        "indexed",
        "kind",
        "line",
        "links",
        "members",
        "name",
        "params",
        "prelude",
        "prose",
        "public",
        "see",
        "short",
        "signature",
        "summary",
    ];
    assert_eq!(keys(item), want);
    assert_eq!(
        keys(item.get("facts").unwrap()),
        ["cost", "empty", "order", "ties", "traps"]
    );
    assert!(text(item, "signature").starts_with("pub fn bsearch"));
    let line = item.get("line").and_then(Value::as_i64).unwrap() as usize;
    let src =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/seq.cp")).unwrap();
    assert!(
        src.lines().nth(line - 1).unwrap().contains("fn bsearch"),
        "line {line}"
    );
    let aliases: Vec<_> = list(item, "aliases")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert!(aliases.contains(&"partition_point"), "{aliases:?}");
    // Every example line points at the file line its code is on.
    for m in ms.iter().filter(|m| {
        m.get("path")
            .and_then(Value::as_str)
            .is_some_and(|p| p.starts_with("std/"))
    }) {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../").to_string() + text(m, "path");
        let src = std::fs::read_to_string(&path).unwrap();
        for i in list(m, "items") {
            for e in list(i, "examples") {
                let line = e.get("line").and_then(Value::as_i64).unwrap() as usize;
                let at = src.lines().nth(line - 1).unwrap_or("");
                assert!(
                    at.trim_start().starts_with("///"),
                    "{path}:{line} is not a doc line: {at}"
                );
            }
        }
    }
}

#[test]
fn doc_distinguishes_getters_from_zero_argument_methods() {
    let d = dir("doc-getters");
    let path = file(
        &d,
        "a.cp",
        b"pub struct Bag:\n    @get pub fn size(self) -> Int = 0\n    pub fn count(self) -> Int = 0\n@get pub fn empty(self: Bag) -> Bool = self.size == 0\n",
    );
    let r = cpl(&["doc", "--format", "json", &path], "");
    assert_eq!(r.exit(), Exit::Ok);
    let items = list(&modules(&r)[0], "items");
    let methods = list(&items[0], "members");
    assert_eq!(items[0].get("getter"), Some(&Value::Bool(false)));
    assert_eq!(methods[0].get("getter"), Some(&Value::Bool(true)));
    assert_eq!(methods[1].get("getter"), Some(&Value::Bool(false)));
    assert_eq!(items[1].get("getter"), Some(&Value::Bool(true)));
}

#[test]
fn doc_definition_points_to_each_name_on_a_shared_line() {
    let d = dir("doc-definition");
    let declaration = "pub struct Pair(pub left: Int, pub right: Int)";
    let path = file(
        &d,
        "a.cp",
        format!("/// Two ends.\r\n{declaration}\r\n").as_bytes(),
    );
    let r = cpl(&["doc", "--format", "json", &path], "");
    assert_eq!(r.exit(), Exit::Ok);
    let pair = &list(&modules(&r)[0], "items")[0];
    let fields = list(pair, "members");
    assert_eq!(fields.len(), 2);
    for entry in std::iter::once(pair).chain(fields) {
        let position = entry.get("definition").unwrap();
        assert_eq!(position.get("line").and_then(Value::as_u32), Some(1));
        let start = declaration.find(text(entry, "name")).unwrap();
        assert_eq!(
            position.get("character").and_then(Value::as_u32),
            Some(start as u32)
        );
    }
}

#[test]
fn doc_bounds_combine_inline_and_where_without_defaults_or_const_types() {
    let d = dir("doc-bounds");
    let path = file(
        &d,
        "a.cp",
        b"pub fn visit<K, V, G: Next<K, List<V>> + Clone, const N: Int, T = Int, M: Folds<V>>(g: G, k: K) where G: Eq, K: Ord + Hash = k\n",
    );
    let r = cpl(&["doc", "--format", "json", &path], "");
    assert_eq!(
        r.exit(),
        Exit::Ok,
        "{}",
        String::from_utf8_lossy(r.stderr())
    );
    let bounds = list(&list(&modules(&r)[0], "items")[0], "bounds");
    assert_eq!(bounds.len(), 3);
    for (row, subject, traits) in [
        (&bounds[0], "G", &["Next<K, List<V>>", "Clone", "Eq"][..]),
        (&bounds[1], "M", &["Folds<V>"][..]),
        (&bounds[2], "K", &["Ord", "Hash"][..]),
    ] {
        assert_eq!(text(row, "subject"), subject);
        let got: Vec<_> = list(row, "traits")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(got, traits);
    }
}

#[test]
fn doc_arguments_keep_nested_types_and_required_labels() {
    let d = dir("doc-arguments");
    let path = file(&d, "a.cp", b"struct Map<K, V>(pub keys: List<K>):\n    pub fn visit(mut self, row: (K, V); while ok: (K, V) -> Bool, limit: Int = 4) -> List<(K, V)> = []\n");
    let r = cpl(&["doc", "--format", "json", &path], "");
    assert_eq!(
        r.exit(),
        Exit::Ok,
        "{}",
        String::from_utf8_lossy(r.stderr())
    );
    let members = list(&list(&modules(&r)[0], "items")[0], "members");
    assert_eq!(text(&members[0], "gives"), "List<K>");
    let args = list(&members[1], "arguments");
    assert_eq!(args.len(), 4);
    assert_eq!(text(&args[0], "name"), "self");
    assert_eq!(text(&args[0], "mode"), "mut");
    assert_eq!(text(&args[1], "type"), "(K, V)");
    assert_eq!(text(&args[2], "label"), "while");
    assert_eq!(text(&args[2], "name"), "ok");
    assert_eq!(text(&args[2], "type"), "(K, V) -> Bool");
    assert_eq!(text(&args[3], "default"), "4");
    assert_eq!(text(&members[1], "gives"), "List<(K, V)>");
}

#[test]
fn every_inventory_name_finds_its_std_spelling() {
    let r = cpl(&["doc", "--format", "json"], "");
    let mut named = std::collections::BTreeSet::new();
    for m in modules(&r) {
        let module = text(m, "name");
        for i in list(m, "items") {
            let owner = text(i, "name");
            if text(i, "kind") != "impl" {
                named.insert(owner.to_string());
                named.insert(format!("std.{module}.{owner}"));
            }
            for member in list(i, "members") {
                named.insert(format!("{owner}.{}", text(member, "name")));
            }
        }
    }
    for row in cpl_api::inventory_rows() {
        for name in row.spellings.iter().flatten() {
            let target = row.target(name);
            assert!(
                named.contains(&target),
                "inventory.md:{} names missing `{target}`",
                row.line
            );
        }
    }
}

#[test]
fn doc_of_a_file_reads_its_items_and_broken_input_rcli_doc() {
    let d = dir("doc");
    let good = file(&d, "a.cp", b"/// Twice `n`. More.\n///\n/// example: `twice(2) == 4`\n@aka(double)\npub fn twice(n: Int) -> Int:\n    n * 2\n\nstruct P(x: Int, y: Int)\n");
    let broken = file(&d, "b.cp", b"fn f(:\n");
    let missing = d.join("none.cp").display().to_string();
    let r = cpl(&["doc", "--format", "json", &good, &broken, &missing], "");
    assert_eq!(r.exit(), Exit::Errors);
    let ms = modules(&r);
    assert_eq!(ms.len(), 2);
    let twice = &list(&ms[0], "items")[0];
    assert_eq!(text(twice, "signature"), "pub fn twice(n: Int) -> Int");
    assert_eq!(text(twice, "summary"), "Twice `n`.");
    assert_eq!(twice.get("line").and_then(Value::as_i64), Some(5));
    assert_eq!(list(twice, "aliases"), [Value::from("double")]);
    assert_eq!(twice.get("public"), Some(&Value::Bool(true)));
    let ex = &list(twice, "examples")[0];
    assert_eq!(ex.get("line").and_then(Value::as_i64), Some(3));
    assert_eq!(text(ex, "expr"), "twice(2)");
    assert_eq!(text(ex, "value"), "4");
    let p = &list(&ms[0], "items")[1];
    assert_eq!(text(p, "kind"), "struct");
    assert_eq!(list(p, "members").len(), 2);
    assert_eq!(text(&ms[1], "name"), "b");
    let err = String::from_utf8_lossy(r.stderr()).to_string();
    assert!(err.contains("none.cp"), "{err}");
}

#[test]
fn doc_reads_a_declaration_the_same_however_it_is_laid_out_rcli_doc() {
    let d = dir("doc-layout");
    let one = file(
        &d,
        "one.cp",
        b"/// A point.\npub struct P<T>(x: T, y: Int)\n\nfn f(a: Int, b: Int) -> Int = a\n",
    );
    let broken = file(&d, "broken.cp", b"/// A point.\npub struct P<T>(\n    x: T,\n    y: Int,\n)\n\nfn f(\n    a: Int,\n    b: Int,\n) -> Int = a\n");
    let r = cpl(&["doc", "--format", "json", &one, &broken], "");
    assert_eq!(r.exit(), Exit::Ok);
    let ms = modules(&r);
    for m in ms {
        let p = &list(m, "items")[0];
        assert_eq!(text(p, "signature"), "pub struct P<T>(x: T, y: Int)");
        assert_eq!(text(p, "summary"), "A point.");
        for field in list(p, "members") {
            assert_eq!(text(field, "doc"), "", "{}", text(m, "name"));
        }
        assert_eq!(
            text(&list(m, "items")[1], "signature"),
            "fn f(a: Int, b: Int) -> Int"
        );
    }
}

#[test]
fn doc_needs_json_and_takes_std_or_files() {
    let parse =
        |argv: &[&str]| Args::parse(&argv.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(parse(&["doc", "std"]).is_err());
    assert!(parse(&["doc", "--format", "json", "std", "a.cp"]).is_err());
    assert!(args(&["doc", "--format", "json"]).std);
    assert!(!args(&["doc", "--json", "a.cp"]).std);
}

/// A compiler panic while answering a request still answers it, with an internal error, so the
/// editor never waits on it; the document version it was on is skipped (audit B3).
#[test]
fn a_request_the_compiler_panics_on_gets_an_internal_error() {
    let mut server = cpl_lsp::Server::new(cpl_api::Workspace::closed());
    let id = cpl_json::Value::Int(7.into());
    let replies = crate::lsp::guarded(&mut server, |_| panic!("bug"), None, Some(id.clone()));
    let [reply] = &replies[..] else {
        panic!("{replies:?}")
    };
    assert_eq!(reply.get("id"), Some(&id));
    assert_eq!(
        reply.at(&["error", "code"]).as_i64(),
        Some(-32603),
        "{reply:?}"
    );
}

/// The editor shows what `cpl check` says (check api.diag-same-as-check, features/diagnostics.md
/// 1): a file opened in a disk workspace as an editor opens it, its text sent and the rest read
/// from disk, one file after another, has `Full` diagnostics equal to those `cpl check --json`
/// reports for it. Over
/// a spread of corpus solutions and conformance cases, and a project whose library has errors.
#[test]
fn the_editors_full_diagnostics_are_what_check_reports() {
    use cpl_api::{diagnostics_json, Change, Depth, FileId, Workspace};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let spread = |dir: PathBuf, every: usize| {
        let mut found = Vec::new();
        let mut walk = vec![dir];
        while let Some(d) = walk.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk.push(p);
                } else if p.extension().is_some_and(|x| x == "cp") {
                    found.push(p);
                }
            }
        }
        found.sort();
        found.into_iter().step_by(every).collect::<Vec<_>>()
    };
    let d = dir("same-as-check");
    std::fs::create_dir_all(d.join("kit")).unwrap();
    file(&d, "cp.toml", b"[libs]\nkit = \"kit\"\n");
    file(
        &d,
        "kit/wrong.cp",
        b"pub fn bad() -> Int = (1\npub fn good() -> Int = 1\n",
    );
    let project = vec![
        PathBuf::from(file(&d, "main.cp", b"use kit.wrong.{bad}\nprint(bad())\n")),
        PathBuf::from(file(
            &d,
            "warn.cp",
            b"let x = 1\nlet x = 2\nprint(x + \"a\")\n",
        )),
    ];
    let mut files = spread(root.join("corpus/problems"), 100);
    files.extend(spread(root.join("spec/conformance"), 200));
    files.extend(project);
    assert!(files.len() > 30, "the spread is too small: {}", files.len());
    let paths: Vec<String> = files.iter().map(|p| p.display().to_string()).collect();
    let argv: Vec<&str> = ["check", "--json"]
        .into_iter()
        .chain(paths.iter().map(String::as_str))
        .collect();
    let check = cpl(&argv, "");
    let reported = check.json().at(&["files"]).as_array().unwrap();
    assert_eq!(reported.len(), paths.len());
    let (mut differ, mut said) = (Vec::new(), 0);
    let mut editor = Workspace::disk();
    for (path, reported) in paths.iter().zip(reported) {
        let reported = reported.at(&["diagnostics"]);
        let text = std::fs::read_to_string(path).unwrap();
        let id = FileId::new(path);
        editor.apply(vec![Change::SetText {
            file: id.clone(),
            text: text.as_str().into(),
        }]);
        let snapshot = editor.snapshot();
        let full = snapshot
            .file(&id)
            .unwrap()
            .diagnostics(Depth::Full)
            .unwrap();
        said += full.len();
        let shown = Value::Array(diagnostics_json(&full, &text));
        if &shown != reported {
            differ.push(format!(
                "{path}:\n  editor: {shown:?}\n  check: {reported:?}"
            ));
        }
        editor.apply(vec![Change::Remove { file: id }]);
    }
    std::fs::remove_dir_all(&d).unwrap();
    assert!(said > 0, "no file has a diagnostic");
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

/// Nesting past the cap, in every shape the syntax nests, is one E0113 from `cpl check`, on the
/// stack `cpl` analyses on, at 1000 and 100000 deep, and what it gives is error-typed: a use of it
/// says nothing more (recovery.md R6). A lambda past the cap is still a function and a
/// pattern binds nothing past it, so those two go unused.
#[test]
fn slow_check_says_nested_too_deep_once_however_deep_the_nesting() {
    let d = dir("nested-too-deep");
    type Shape = (&'static str, fn(usize) -> String);
    let shapes: [Shape; 11] = [
        ("parens", |n| {
            format!("let x = {}1{}\nprint(x)\n", "(".repeat(n), ")".repeat(n))
        }),
        ("chain", |n| {
            format!("let x = {}1\nprint(x)\n", "1 + ".repeat(n))
        }),
        ("negations", |n| {
            format!("let x = {}1\nprint(x)\n", "-".repeat(n))
        }),
        ("calls", |n| {
            format!("fn f() -> Int = 1\nlet x = f{}\nprint(x)\n", "()".repeat(n))
        }),
        ("fields", |n| {
            format!("let a = 1\nlet x = a{}\nprint(x)\n", ".b".repeat(n))
        }),
        ("lists", |n| {
            format!("let x = {}1{}\nprint(x)\n", "[".repeat(n), "]".repeat(n))
        }),
        ("parens around lists", |n| {
            let (open, close) = ("([".repeat(n / 2), "])".repeat(n / 2));
            format!("let x = {open}1{close}\nprint(x)\n")
        }),
        ("lambdas", |n| {
            format!("let x = {}x => 1\n", "x => ".repeat(n))
        }),
        ("types", |n| {
            format!(
                "let x: {}Int{} = 0\nprint(x)\n",
                "List<".repeat(n),
                ">".repeat(n)
            )
        }),
        ("patterns", |n| {
            format!("let {}x{} = 0\n", "(".repeat(n), ",)".repeat(n))
        }),
        ("ifs", |n| {
            format!(
                "let a = true\nlet x = {}1{}\nprint(x)\n",
                "if a: (".repeat(n),
                ") else: 0".repeat(n)
            )
        }),
    ];
    let files: Vec<(String, String)> = (shapes.iter())
        .flat_map(|(shape, nest)| [1000, 100_000].map(|n| (format!("{shape} {n}"), nest(n))))
        .map(|(name, text)| {
            let path = file(
                &d,
                &format!("{}.cp", name.replace(' ', "")),
                text.as_bytes(),
            );
            (path, name)
        })
        .collect();
    let analysis = std::thread::Builder::new().stack_size(cpl_api::ANALYSIS_STACK);
    analysis
        .spawn(move || {
            // Check every input on the CLI analysis stack, loading std once.
            let argv: Vec<_> = ["check", "--json"]
                .into_iter()
                .chain(files.iter().map(|(path, _)| path.as_str()))
                .collect();
            let check = cpl(&argv, "");
            let reported = check.json().at(&["files"]).as_array().unwrap();
            assert_eq!(reported.len(), files.len());
            for ((path, name), result) in files.iter().zip(reported) {
                assert_eq!(result.at(&["path"]).as_str(), Some(path.as_str()));
                let codes: Vec<_> = result
                    .at(&["diagnostics"])
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d.at(&["code"]).as_str().unwrap())
                    .collect();
                assert_eq!(codes, ["E0113"], "{name} deep");
            }
        })
        .unwrap()
        .join()
        .expect("checks within the analysis stack");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn build_writes_the_same_judge_file_to_disk_and_stdout_rcli_2() {
    let d = dir("build");
    let path = file(&d, "a.cp", b"// judge: codeforces\nprint(17)\n");
    let disk = cpl(&["build", "--json", &path], "");
    assert_eq!(disk.exit(), Exit::Ok);
    let [(dest, cpp)] = disk.writes() else {
        panic!()
    };
    assert_eq!(Path::new(dest), d.join("a.cpp"));
    assert!(cpp.contains("int main("));
    assert_eq!(
        disk.json().get("bytes"),
        Some(&Value::Int(cpp.len() as i64))
    );
    assert_eq!(
        disk.json().get("judge").unwrap().as_str(),
        Some("codeforces")
    );
    let json = disk.json();
    let sizes = json.get("sizes").unwrap().as_array().unwrap();
    let total: i64 = sizes
        .iter()
        .map(|part| part.get("bytes").unwrap().as_i64().unwrap())
        .sum();
    assert_eq!(total, cpp.len() as i64);
    assert!(sizes
        .iter()
        .any(|part| part.get("part").unwrap().as_str() == Some("runtime")));
    assert!(cpp.rfind("#include").unwrap() < cpp.rfind("#pragma GCC target").unwrap());
    let stream = cpl(&["build", &path, "-o", "-"], "");
    assert_eq!(stream.text(), cpp.as_bytes());
    assert!(stream.writes().is_empty());
    assert!(String::from_utf8_lossy(stream.stderr()).contains("For judge `codeforces`"));
}

#[test]
fn build_preserves_source_and_writes_nothing_on_errors_rcli_1() {
    let d = dir("build-errors");
    let path = file(&d, "a.cp", b"print(1)\n");
    let alias = d.join("./a.cp");
    let invalid = file(&d, "b.cp", b"print(unknown_name)\n");
    for r in [
        cpl(&["build", &path, "-o", alias.to_str().unwrap()], ""),
        cpl(&["build", &invalid], ""),
    ] {
        assert_eq!(r.exit(), Exit::Errors);
        assert!(r.writes().is_empty());
        assert!(!r.stderr().is_empty());
    }
}

#[test]
fn build_levels_select_runtime_checks_and_keep_judge_directives() {
    let d = dir("build-checks");
    let path = file(
        &d,
        "a.cp",
        b"// judge: codeforces\nlet x = read<Int>()\nassert x != 7\nprint(10 / x)\nprint(x + 1)\n",
    );
    let default = cpl(&["build", "--json", &path], "");
    for level in ["none", "traps", "all"] {
        let report = cpl(&["build", "--checks", level, "--json", &path], "");
        assert_eq!(report.exit(), Exit::Ok);
        assert_eq!(report.json().get("checks").unwrap().as_str(), Some(level));
        let [(_, cpp)] = report.writes() else {
            panic!()
        };
        assert!(cpp.contains("#pragma GCC target"));
        assert_eq!(cpp.contains("R0401"), level != "none");
        assert_eq!(cpp.contains("R0203"), level != "none");
        assert_eq!(cpp.contains("__builtin_add_overflow"), level == "all");
        if level == "none" {
            assert_eq!(report.writes(), default.writes());
        }
    }
}

#[test]
fn fix_reports_only_remaining_diagnostics_and_writes_only_changes() {
    let d = dir("fix");
    let path = file(&d, "list.cp", b"let xs = [1, 2]\nprint(yes(1 in xs))\n");
    let bad = file(&d, "bad.cp", b"print(unknown_name)\n");
    let report = cpl(&["fix", "--json", &path, &bad], "");
    assert_eq!(report.exit(), Exit::Errors);
    let files = report.json().at(&["files"]).as_array().unwrap();
    assert_eq!(files[0].at(&["applied"]).as_usize(), Some(1));
    assert_eq!(files[0].at(&["ok"]).as_bool(), Some(true));
    assert!(files[0].at(&["diagnostics"]).as_array().unwrap().is_empty());
    assert_eq!(files[1].at(&["applied"]).as_usize(), Some(0));
    assert_eq!(files[1].at(&["ok"]).as_bool(), Some(false));
    let expected = "let xs = [1, 2]\nprint(yes(xs.contains(1)))\n";
    assert_eq!(report.writes(), &[(path.clone(), expected.to_owned())]);
    std::fs::write(&path, expected).unwrap();
    let again = cpl(&["fix", &path], "");
    assert_eq!(again.exit(), Exit::Ok);
    assert!(again.writes().is_empty());
}

#[test]
fn migrate_previews_a_folder_and_only_applies_removed_spellings() {
    let d = dir("migrate");
    let nested = d.join("problems");
    std::fs::create_dir(&nested).unwrap();
    let path = file(&nested, "old.cp", b"domain V = 0..3\nprint(V.bounds)\n");
    file(&d, "lint.cp", b"var n = read<Int>()\nprint(n)\n");
    let folder = d.to_str().unwrap();
    let preview = cpl(&["migrate", "--check", folder], "");
    assert_eq!(preview.exit(), Exit::Errors);
    assert!(preview.writes().is_empty());
    let panel = preview.json().at(&["view", "panel"]).as_str().unwrap();
    assert!(panel.contains("-print(V.bounds)\n+print(V.cuts)"));
    let report = cpl(&["migrate", "--json", folder], "");
    assert_eq!(report.exit(), Exit::Ok);
    let files = report.json().at(&["files"]).as_array().unwrap();
    assert_eq!(files[0].at(&["changed"]).as_bool(), Some(false));
    assert_eq!(files[1].at(&["applied"]).as_usize(), Some(1));
    let expected = "domain V = 0..3\nprint(V.cuts)\n";
    assert_eq!(report.writes(), &[(path.clone(), expected.into())]);
    std::fs::write(&path, expected).unwrap();
    let again = cpl(&["migrate", "--check", folder], "");
    assert_eq!(again.exit(), Exit::Ok);
    assert!(again.writes().is_empty());
    file(&d, "manual.cp", b"let xs = [1, 2]\nprint(yes(1 in xs))\n");
    let manual = cpl(&["migrate", folder], "");
    assert_eq!(manual.exit(), Exit::Errors);
    assert!(manual.writes().is_empty());
    assert!(String::from_utf8_lossy(manual.stderr()).contains("E0606"));
}

#[test]
fn uppercase_fix_tracks_the_source_item_of_every_use_and_avoids_collisions() {
    let d = dir("uppercase");
    let source = "let N = read<Int>()\nprint(N + N)\nprint(N)\n";
    let path = file(&d, "rename.cp", source.as_bytes());
    let result = cpl(&["fix", &path], "");
    assert_eq!(result.exit(), Exit::Ok);
    assert_eq!(result.writes(), &[(path.clone(), source.replace('N', "n"))]);
    for conflict in [
        format!("let n = 1\n{source}"),
        format!("{source}let n = 1\n"),
    ] {
        std::fs::write(&path, conflict).unwrap();
        let result = cpl(&["fix", &path], "");
        assert_eq!(result.exit(), Exit::Errors);
        assert!(result.writes().is_empty());
    }
}

#[test]
fn fix_rejects_a_rewrite_that_introduces_a_new_error() {
    let d = dir("unsafe-fix");
    // The suggested contains call returns Bool, so applying it uncovers E0302.
    let path = file(&d, "list.cp", b"let xs = [1, 2]\nlet x: Int = 1 in xs\n");
    let result = cpl(&["fix", "--json", &path], "");
    assert_eq!(result.exit(), Exit::Errors);
    assert!(result.writes().is_empty());
    let files = result.json().at(&["files"]).as_array().unwrap();
    assert_eq!(files[0].at(&["applied"]).as_usize(), Some(0));
    let diagnostics = files[0].at(&["diagnostics"]).as_array().unwrap();
    assert_eq!(diagnostics[0].at(&["code"]).as_str(), Some("E0606"));
}

#[test]
fn repeated_labels_warn_and_fix_only_explicit_matching_names() {
    let d = dir("labels");
    let src = "fn f(a: Int, b: Int) -> Int = a + b\nlet a = 3\nlet b = 4\nlet r = (a: a, b: a)\nprint(f(a:, b: b), r.a)\n";
    let path = file(&d, "labels.cp", src.as_bytes());
    let lint = cpl(&["lint", "--json", &path], "");
    assert_eq!(lint.exit(), Exit::Ok, "{:?}", lint.json());
    let ds = list(&list(lint.json(), "files")[0], "diagnostics");
    assert_eq!(ds.len(), 2);
    for diag in ds {
        assert_eq!(text(diag, "code"), "L0209");
        assert_eq!(text(diag, "severity"), "warning");
    }
    let fix = cpl(&["fix", &path], "");
    assert_eq!(fix.exit(), Exit::Ok);
    assert_eq!(
        fix.writes()[0].1,
        src.replace("a: a,", "a:,").replace("b: b)", "b:)")
    );
}

#[test]
fn lint_levels_in_scope_override_the_project_for_reports_and_edits() {
    let d = dir("lint-levels");
    file(
        &d,
        "cp.toml",
        b"[lints]\nstyle = \"allow\"\nvar_never_reassigned = \"deny\"\n",
    );
    let src = "with lint(var_never_reassigned: allow):\n    var inside = 1\n    print(inside)\nvar outside = 2\nprint(outside)\n";
    let path = file(&d, "levels.cp", src.as_bytes());
    let report = cpl(&["lint", "--json", &path], "");
    assert_eq!(report.exit(), Exit::Errors);
    let ds = list(&list(report.json(), "files")[0], "diagnostics");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(text(&ds[0], "code"), "L0201");
    assert_eq!(text(&ds[0], "severity"), "error");
    assert_eq!(cpl(&["check", &path], "").exit(), Exit::Ok);
    let fixed = cpl(&["fix", &path], "");
    assert_eq!(
        fixed.writes()[0].1,
        src.replace("var outside", "let outside")
    );
}

#[test]
fn unknown_lint_names_point_to_their_own_file_once() {
    let d = dir("unknown-lint");
    let project = file(&d, "cp.toml", b"[lints]\nstyle = \"warn\"\nmemory_mb = 64\n  float_equals = \"allow\"\nfloat_equality = \"warn\"\n");
    let first = file(&d, "a.cp", b"with lint(not_a_real_lint: allow)\nprint(1)\n");
    let second = file(&d, "b.cp", b"with lint(float_equality: allow)\nprint(2)\n");
    let report = cpl(&["lint", "--json", &first, &second], "");
    assert_eq!(report.exit(), Exit::Errors);
    let files = list(report.json(), "files");
    assert_eq!(files.len(), 3, "{files:?}");
    assert_eq!(text(&files[2], "path"), project);
    assert!(list(&files[1], "diagnostics").is_empty());
    for (index, line) in [(0, 1), (2, 4)] {
        let ds = list(&files[index], "diagnostics");
        assert_eq!(ds.len(), 1, "{ds:?}");
        assert_eq!(text(&ds[0], "code"), "L0001");
        assert_eq!(
            ds[0].get("start").unwrap().get("line").unwrap().as_usize(),
            Some(line)
        );
    }
}

#[test]
fn library_lint_names_are_valid_for_scopes_and_project_settings() {
    let d = dir("library-lints");
    std::fs::create_dir_all(d.join("kit")).unwrap();
    file(
        &d,
        "cp.toml",
        b"[libs]\nkit = \"kit\"\n[lints]\nsquare_by_hand = \"warn\"\n",
    );
    file(&d, "kit/math.cp", b"@lint(square_by_hand, from: \"x * x\", to: \"sq(x)\")\npub fn sq(x: Int) -> Int = x * x\n");
    let path = file(
        &d,
        "a.cp",
        b"use kit.math.{sq}\nwith lint(square_by_hand: allow)\nprint(sq(2))\n",
    );
    let other = file(&d, "b.cp", b"with lint(square_by_hand: allow)\nprint(2)\n");
    let report = cpl(&["lint", "--json", &other, &path], "");
    let files = list(report.json(), "files");
    // Both files share the project settings, but only one imports the lint.
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(list(&files[1], "diagnostics").is_empty(), "{files:?}");
    let errors = list(&files[0], "diagnostics");
    assert_eq!(errors.len(), 1);
    assert_eq!(text(&errors[0], "code"), "L0001");
}

#[test]
fn float_equality_uses_inferred_operand_types_and_scoped_levels() {
    let d = dir("float-equality");
    file(&d, "cp.toml", b"[lints]\nfloat_equality = \"deny\"\n");
    let path = file(&d, "main.cp", b"fn value() -> F64 = 1.25\nfn differs(x: F64) -> Bool = x != value()\nprint(yes(value() == value()))\nprint(yes(1 == 2), yes(value() < 2.0))\nwith lint(float_equality: allow):\n    print(yes(1.0 != value()))\n");
    let report = cpl(&["lint", "--json", &path], "");
    assert_eq!(report.exit(), Exit::Errors);
    let ds = list(&list(report.json(), "files")[0], "diagnostics");
    assert_eq!(ds.len(), 2, "{ds:?}");
    for (diag, line) in ds.iter().zip([2, 3]) {
        assert_eq!(text(diag, "code"), "L0301", "{diag:?}");
        assert_eq!(text(diag, "severity"), "error");
        assert_eq!(
            diag.get("start").unwrap().get("line").unwrap().as_usize(),
            Some(line)
        );
        assert!(list(diag, "fixes").is_empty());
    }
}

#[test]
fn repeated_literals_count_distinct_lines_and_exclude_input_bounds() {
    let d = dir("repeated-literals");
    let path = file(
        &d,
        "main.cp",
        br#"let n: 1..=1000000 = read()
let m = read<1..=1000000>()
print(1000000, 1e6)
print(999, 1000, 1000)
print(999, 1_000)
print(999, 1000)
@test
fn example():
    assert 1000000 > 999
"#,
    );
    let report = cpl(&["lint", "--json", &path], "");
    assert_eq!(report.exit(), Exit::Ok);
    let ds = list(&list(report.json(), "files")[0], "diagnostics");
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert_eq!(text(&ds[0], "code"), "L0506");
    assert_eq!(
        ds[0].get("start").unwrap().get("line").unwrap().as_usize(),
        Some(6)
    );
}

#[test]
fn release_uses_the_profile_stack_and_checks_overflow_by_default() {
    let d = dir("release-stack");
    file(
        &d,
        "cp.toml",
        b"[judge.small]\nextends = \"generic\"\nthread_stack_mb = 16\n",
    );
    let path = file(&d, "a.cp", b"// judge: small\nprint(read<Int>() + 1)\n");
    let build = cpl(&["build", &path], "");
    assert!(build.writes()[0].1.contains("0x1000000"));
    let run = cpl(
        &["run", "--release", "--json", &path],
        "9223372036854775807",
    );
    assert_eq!(run.exit(), Exit::ProgramFailed);
    assert!(text(run.json(), "stderr").contains("9223372036854775807 + 1"));
}

#[test]
fn stress_saves_a_shrunk_failure_and_replays_it_first() {
    let d = dir("stress");
    let alt = "@alt(program)\nfn brute():\n    let n: 1..=8 = read()\n    print(n + 1)\n";
    let src = file(
        &d,
        "main.cp",
        format!("{alt}let n: 1..=8 = read()\nprint(2 * n)\n").as_bytes(),
    );
    let saved = d.join("main.tests/stress-4.in");
    let r = cpl(&["stress", "--seed", "4", &src], "");
    assert_eq!(r.exit(), Exit::Errors, "{r:?}");
    // 1 is the only agreeing input, so the smallest failing one is 2.
    assert_eq!(
        r.writes(),
        [(saved.display().to_string(), "2\n".to_string())]
    );
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(&saved, "1\n").unwrap();
    let text = |r: &Report| String::from_utf8_lossy(r.text()).into_owned();
    let r = cpl(&["stress", "--seed", "4", "--cases", "0", &src], "");
    assert_eq!(
        (r.exit(), text(&r)),
        (Exit::Ok, "the saved case passes; 0 cases agree\n".into())
    );
    std::fs::write(&saved, "3\n").unwrap();
    let r = cpl(&["stress", "--seed", "4", &src], "");
    assert_eq!(r.exit(), Exit::Errors);
    assert!(text(&r).starts_with("FAIL on the saved case"), "{r:?}");
    assert!(r.writes().is_empty());
}

#[test]
fn stress_substitutes_an_inner_alt_at_its_calls() {
    let d = dir("stress-inner");
    let text = |r: &Report| String::from_utf8_lossy(r.text()).into_owned();
    let program = |slow: &str| {
        format!("fn twice(n: Int) -> Int = 2 * n\n@alt(twice)\nfn twice_slow(n: Int) -> Int = {slow}\nlet n: 1..=8 = read()\nprint(twice(n) + 1)\n")
    };
    let src = file(&d, "agree.cp", program("n + n").as_bytes());
    let r = cpl(&["stress", "--seed", "1", &src], "");
    assert_eq!((r.exit(), text(&r)), (Exit::Ok, "100 cases agree\n".into()));
    let src = file(
        &d,
        "differ.cp",
        program("if n == 5: 11 else: n + n").as_bytes(),
    );
    let r = cpl(&["stress", "--seed", "1", &src], "");
    assert_eq!(r.exit(), Exit::Errors, "{r:?}");
    let out = text(&r);
    assert!(
        out.contains("twice_slow:\n12\n") && out.contains("input:\n5\n"),
        "{out}"
    );
    // Every input differs, so shrinking stops at the read's lower bound, never below it.
    let src = file(&d, "always.cp", program("n + n + 1").as_bytes());
    let out = text(&cpl(&["stress", "--seed", "1", &src], ""));
    assert!(out.contains("input:\n1\n"), "{out}");
}

#[test]
fn stress_reruns_with_caches_cold() {
    let d = dir("stress-cold");
    let program = |get: &str| {
        format!("struct Counter:\n    @cache hits: Int\n\n    fn get(self) -> Int:\n        {get}\n\nfn reads(n: Int) -> Int:\n    let c = Counter(0)\n    for _ in 0..n: let _ = c.get()\n    c.get()\n\nlet n: 1..=8 = read()\nprint(reads(n))\n")
    };
    // A cache that only remembers an answer agrees cold.
    let src = file(
        &d,
        "agree.cp",
        program("if self.hits == 0: self.hits = 7\n        self.hits").as_bytes(),
    );
    let r = cpl(&["stress", "--seed", "1", &src], "");
    assert_eq!(r.exit(), Exit::Ok, "{r:?}");
    // One the answer depends on disagrees, at the smallest input.
    let src = file(
        &d,
        "differ.cp",
        program("self.hits += 1\n        self.hits").as_bytes(),
    );
    let r = cpl(&["stress", "--seed", "1", &src], "");
    let out = String::from_utf8_lossy(r.text()).into_owned();
    assert_eq!(r.exit(), Exit::Errors, "{out}");
    assert!(
        out.contains("solution:\n2\n\ncaches cold:\n1\n") && out.contains("input:\n1\n"),
        "{out}"
    );
}

#[test]
fn stress_samples_the_laws_of_built_values_unless_laws_are_off() {
    let d = dir("stress-laws");
    let src = file(
        &d,
        "sub.cp",
        b"struct Sub(z: Int)\nimpl Op<Int> for Sub:\n    fn op(self, a: Int, b: Int) -> Int = a - b\nimpl Commutative<Int> for Sub\nfn total(n: Int) -> Int = Sub(0).op(n, 1)\n@alt(total)\nfn total_slow(n: Int) -> Int = n - 1\nlet n: 1..=8 = read()\nprint(total(n))\n",
    );
    // The alternate agrees; only the broken law fails, by name.
    let r = cpl(&["stress", "--seed", "1", &src], "");
    let out = String::from_utf8_lossy(r.text()).into_owned();
    assert_eq!(r.exit(), Exit::Errors, "{out}");
    assert!(out.contains("law comm does not hold"), "{out}");
    let r = cpl(&["stress", "--seed", "2", "--laws=off", &src], "");
    assert_eq!(r.exit(), Exit::Ok, "{r:?}");
}
