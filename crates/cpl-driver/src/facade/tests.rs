use super::*;
use crate::front::items::{Items, Parse};
use cpl_db::db::Query;

fn items(s: &Session, file: &str) -> usize {
    let file = FileId::new(file);
    let w = s.work(&file).unwrap();
    (w.db.get::<Items>(&(file, modules::PROGRAM.into()))).map_or(0, |v| v.len())
}

fn parsed(s: &Session) -> usize {
    let w = s.work.lock().unwrap();
    w.db.computed().get(Parse::NAME).copied().unwrap_or(0)
}

/// A session at a new snapshot reparses the file whose text changed, and nothing else; the
/// session it came from still answers for its own snapshot.
#[test]
fn a_session_at_a_new_snapshot_reparses_only_what_changed() {
    let one = (Snapshot::new(World::Closed))
        .with_file("a.cp", "fn f() -> Int:\n    return 1\n")
        .with_file("b.cp", "fn g() -> Int:\n    return 2\n");
    let s1 = Session::open(one.clone());
    assert_eq!((items(&s1, "a.cp"), items(&s1, "b.cp")), (1, 1));
    let before = parsed(&s1);
    let two = one.with_file(
        "b.cp",
        "fn g() -> Int:\n    return 3\n\nfn h() -> Int:\n    return 4\n",
    );
    let s2 = s1.at(two.clone());
    assert_eq!((items(&s2, "a.cp"), items(&s2, "b.cp")), (1, 2));
    assert_eq!(parsed(&s2) - before, 1);
    assert_eq!(items(&s1, "b.cp"), 1);
    let s3 = s2.at(two.without_file(&FileId::new("a.cp")));
    assert_eq!((items(&s3, "a.cp"), items(&s3, "b.cp")), (0, 2));
}

/// Each file under `from`, copied to the same place under `to`.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, q) = (e.path(), to.join(e.file_name()));
        match p.is_dir() {
            true => copy_dir(&p, &q),
            false => drop(std::fs::copy(&p, &q).unwrap()),
        }
    }
}

/// A std directory a host names is read when a snapshot is made, into the session's database:
/// an edit to it is seen with no rebuild, and only the edited std file is parsed again.
#[test]
fn slow_a_std_edit_is_seen_with_no_rebuild() {
    let dir = std::env::temp_dir().join(format!("cpl-std-edit-{}", std::process::id()));
    copy_dir(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../std")),
        &dir,
    );
    let probe = dir.join("probe.cp");
    std::fs::write(&probe, "pub fn probe() -> Int = 41\n").unwrap();
    let src = "use std.probe.{probe}\nprint(probe() + 1)\n";
    let snapshot = || (Snapshot::new(World::Closed).with_std_dir(&dir)).with_file("p.cp", src);
    let run = |s: &Session| s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
    let s1 = Session::open(snapshot());
    assert_eq!(run(&s1).ok().as_deref(), Some("42\n"));
    let before = parsed(&s1);
    std::fs::write(&probe, "pub fn probe() -> Int = 1\n").unwrap();
    let s2 = s1.at(snapshot());
    assert_eq!(run(&s2).ok().as_deref(), Some("2\n"));
    assert_eq!(parsed(&s2) - before, 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A std module's own file answers the same alone as after programs that use that module, in
/// one session: the old Session's lint of `std/ops.cp` and `std/search.cp` depends on what it
/// checked first.
#[test]
fn slow_a_std_modules_own_file_answers_the_same_after_programs_that_use_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let users = [
        "corpus/problems/ioi07p1/port.cp",
        "spec/conformance/std-models/search.cp",
        "spec/conformance/std-models/logical.cp",
    ];
    for own in ["std/ops.cp", "std/search.cp"] {
        let said = |s: &Session| s.diagnostics(own, Layer::Program).to_vec();
        let alone = said(&Session::open(
            Snapshot::new(World::Closed).with_file(own, read(own)),
        ));
        let before =
            (users.iter()).fold(Snapshot::new(World::Closed), |s, u| s.with_file(u, read(u)));
        let first = Session::open(before.clone());
        for u in users {
            first.diagnostics(u, Layer::Program);
        }
        let after = said(&first.at(before.with_file(own, read(own))));
        assert_eq!(alone, after, "{own}");
    }
}

/// Every logged query key names its items by path and its parts by field, never by an item
/// number or `Debug` text (signals.md 1a): what an agent filters `--log query@ITEM` on.
#[test]
fn logged_query_keys_name_items_by_path() {
    use cpl_base::log::{Event, Level, Sink, Topic};
    #[derive(Default)]
    struct Keep(Mutex<Vec<String>>);
    impl Sink for Keep {
        fn on(&self, topic: Topic, _: Level, _: Option<&str>) -> bool {
            topic == Topic::Query
        }
        fn wants(&self, topic: Topic, _: Level) -> bool {
            topic == Topic::Query
        }
        fn emit(&self, e: &Event<'_>) {
            let fields: Vec<String> = e.fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let line = format!("{} {}", e.item.unwrap_or(""), fields.join(" "));
            self.0.lock().unwrap().push(line);
        }
    }
    let keep = Arc::new(Keep::default());
    let src = "fn twice(x: Int) -> Int = x * 2\nprint(twice(3))\n";
    let s = Session::logged(
        Snapshot::new(World::Closed).with_file("p.cp", src),
        keep.clone(),
    );
    let out = s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
    assert_eq!(out.ok().as_deref(), Some("6\n"));
    let lines = keep.0.lock().unwrap();
    let bad: Vec<&String> = (lines.iter())
        .filter(|l| l.contains("ItemNo") || l.contains('#') || l.contains("FileId"))
        .collect();
    assert!(
        bad.is_empty(),
        "{} of {} unnamed: {:?}",
        bad.len(),
        lines.len(),
        &bad[..bad.len().min(5)]
    );
    assert!(
        lines.iter().any(|l| l.contains("twice")),
        "no key names `twice`"
    );
}

/// A run reports each call of each fn the log wants, nested in the call that made it, through
/// `RunInput::log` (signals.md, automatic tracing).
#[test]
fn a_logged_run_reports_each_call_nested() {
    use crate::tests::events::Calls;
    let src = "fn f(k: Int) -> Int = if k == 0: 0 else: 1 + f(k - 1)\nprint(f(2))\n";
    let s = Session::open(Snapshot::new(World::Closed).with_file("p.cp", src));
    let Ok(p) = s.program("p.cp", &Entry::Program) else {
        panic!("builds")
    };
    let calls = Arc::new(Calls::of("f"));
    let mut input = p.0.input("");
    input.log = Some(cpl_ir::run::RunLog::to(calls.clone()));
    assert_eq!(p.run_on(input).output, "2\n");
    // The optimizer may inline the outermost call, so check the shape, not the count.
    let seen = calls.nested();
    assert!(seen >= 2, "{seen}");
}

/// A sink that keeps each event of one topic as `ITEM what k=v ..`, indented by scope.
struct Keep(Mutex<(Vec<String>, usize)>, cpl_base::log::Topic);

impl cpl_base::log::Sink for Keep {
    fn on(&self, t: cpl_base::log::Topic, _: cpl_base::log::Level, _: Option<&str>) -> bool {
        self.1 == t
    }
    fn wants(&self, t: cpl_base::log::Topic, _: cpl_base::log::Level) -> bool {
        self.1 == t
    }
    fn emit(&self, e: &cpl_base::log::Event<'_>) {
        let mut k = self.0.lock().unwrap();
        let fields: Vec<String> = e.fields.iter().map(|(n, v)| format!("{n}={v}")).collect();
        let line = format!(
            "{}{} {} {}",
            "  ".repeat(k.1),
            e.item.unwrap_or(""),
            e.what,
            fields.join(" ")
        );
        k.0.push(line);
    }
    fn scope(&self, open: bool) {
        let mut k = self.0.lock().unwrap();
        k.1 = if open { k.1 + 1 } else { k.1 - 1 };
    }
}

/// Overload choice is traced: each call names the forms of its fn, in its scope, with why each
/// was or was not chosen (signals.md 4.2).
#[test]
fn overload_choice_says_why_each_form_lost() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Decls));
    let src = "fn g(a: Int) -> Int = a\nfn g(a: Int, b: Int) -> Int = a + b\n\
fn g(a: Int; by: Int) -> Int = a * by\nprint(g(1, 2))\n";
    let s = Session::logged(
        Snapshot::new(World::Closed).with_file("p.cp", src),
        keep.clone(),
    );
    let out = s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
    assert_eq!(out.ok().as_deref(), Some("3\n"));
    let k = keep.0.lock().unwrap();
    let mine: Vec<&str> = (k.0.iter())
        .filter(|l| l.trim_start().starts_with("g "))
        .map(|l| l.as_str())
        .collect();
    assert_eq!(
        mine,
        [
            "g overload labels= positional=2 forms=3 found=true",
            "  g form params=a why=count",
            "  g form params=a b why=chosen",
            "  g form params=a by why=required",
        ]
    );
}

/// Inference is traced: each local bound with an open type names the type it got and the
/// use that decided it, at the top level and in a fn (signals.md 4.2).
#[test]
fn inferred_local_names_the_use_that_decided_it() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Check));
    let src = "var q = []\nq.push((1, 0))\nfn go(n: Int) -> Int:\n    var best = []\n    \
best.push(n * 2)\n    let s = best[0] + 1\n    s\nprint(go(2), q.len)\n";
    let s = Session::logged(
        Snapshot::new(World::Closed).with_file("p.cp", src),
        keep.clone(),
    );
    let out = s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
    assert_eq!(out.ok().as_deref(), Some("5 1\n"));
    let k = keep.0.lock().unwrap();
    let mut mine: Vec<&str> = (k.0.iter())
        .filter(|l| l.starts_with("main local ") || l.starts_with("go local "))
        .map(|l| l.as_str())
        .collect();
    mine.sort_unstable();
    assert_eq!(
        mine,
        [
            "go local name=best ty=List<Int> by=best.push(n * 2)",
            "main local name=q ty=List<Tuple2<Int, Int>> by=q.push((1, 0))",
        ]
    );
}

/// Each bound the solver takes up is traced with what became of it, so one met by mistake as
/// a bound met before shows (fuzz seed 76: `List(List(xs))` left its items an error).
#[test]
fn each_conversion_bound_is_met_on_its_own() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Check));
    let src = "let l2 = [1, 2]\nlet l3 = List(l2)\nlet l4 = List(l3)\nprint(l4)\n";
    let s = Session::logged(
        Snapshot::new(World::Closed).with_file("p.cp", src),
        keep.clone(),
    );
    let out = s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
    assert_eq!(out.ok().as_deref(), Some("1 2\n"));
    let k = keep.0.lock().unwrap();
    let into: Vec<&str> = (k.0.iter())
        .filter(|l| l.starts_with("main bound") && l.contains(" tr=Into "))
        .map(|l| l.as_str())
        .collect();
    let got = |g: &str| into.iter().filter(|l| l.ends_with(g)).count();
    assert_eq!(got("got=asked"), 2, "{into:?}");
    assert_eq!(got("got=met") + got("got=met by its head"), 2, "{into:?}");
    assert_eq!(got("got=met again"), 0, "{into:?}");
}

/// A unified pair names the item it was unified in, so `--log unify=trace@ITEM` selects it.
#[test]
fn a_unified_pair_names_its_item() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Unify));
    let src = "fn go(n: Int) -> Int:\n    let m = n + 1\n    m\nprint(go(1))\n";
    let s = Session::logged(
        Snapshot::new(World::Closed).with_file("p.cp", src),
        keep.clone(),
    );
    let out = s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
    assert_eq!(out.ok().as_deref(), Some("2\n"));
    let k = keep.0.lock().unwrap();
    assert!(k.0.iter().any(|l| l.starts_with("go pair")), "{:?}", k.0);
    assert!(!k.0.iter().any(|l| l.starts_with(" pair")), "{:?}", k.0);
}

/// A logged run that traps says where, as one `run.trap` event with the calls it left,
/// innermost first, each at its line (signals.md, automatic tracing).
#[test]
fn a_logged_trap_names_its_calls() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Run));
    let src = "fn at(xs: List<Int>, i: Int) -> Int:\n    xs[i]\nfn go(xs: List<Int>) -> Int:\n    \
at(xs, 5) + 1\nprint(go([1, 2]))\n";
    let s = Session::open(Snapshot::new(World::Closed).with_file("p.cp", src));
    let Ok(p) = s.program("p.cp", &Entry::Program) else {
        panic!("builds")
    };
    let mut input = p.0.input("");
    input.log = Some(cpl_ir::run::RunLog::to(keep.clone()));
    assert!(p.run_on(input).trap.is_some());
    let k = keep.0.lock().unwrap();
    let traps: Vec<&String> = k.0.iter().filter(|l| l.contains(" trap ")).collect();
    assert_eq!(traps.len(), 1, "{:?}", k.0);
    let t = traps[0];
    assert!(t.contains("line=2") && t.contains("depth="), "{t}");
    assert!(t.contains("go:4"), "{t}");
}

#[test]
fn the_last_pass_dumped_is_the_optimized_ir() {
    let src = "fn twice(n: Int) -> Int:\n    let a = n + n\n    a\nvar t = 0\nfor i in 0..3:\n    t += twice(i)\nprint(t)\n";
    let s = Session::open(Snapshot::new(World::Closed).with_file("p.cp", src));
    let Ok(passes) = s.dump_passes("p.cp") else {
        panic!("builds")
    };
    let names: Vec<&str> = passes.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names,
        ["facts", "localize", "borrow", "last", "fold", "forward"]
    );
    let Ok(opt) = s.dump("p.cp", IrStage::Optimized) else {
        panic!("builds")
    };
    let last = &passes[passes.len() - 1].1;
    assert_eq!(last.len(), opt.len());
    for (a, b) in last.iter().zip(&opt) {
        assert_eq!((&a.item, &a.text), (&b.item, &b.text));
    }
    assert!(
        opt.iter().any(|f| f.item == "twice"),
        "{:?}",
        opt.iter().map(|f| &f.item).collect::<Vec<_>>()
    );
}

/// A sink that wants every event changes no answer: the same IR after each pass, the same
/// optimized program and the same output as a session that logs nothing (signals.md section 8).
#[test]
fn logging_every_event_changes_no_answer() {
    use cpl_base::log::{Event, Level, Sink, Topic};
    #[derive(Default)]
    struct All(Mutex<usize>);
    impl Sink for All {
        fn on(&self, _: Topic, _: Level, _: Option<&str>) -> bool {
            true
        }
        fn emit(&self, _: &Event<'_>) {
            *self.0.lock().unwrap() += 1;
        }
    }
    let src = "fn twice(n: Int) -> Int:\n    let a = n + n\n    a\nvar t = 0\nfor i in 0..3:\n    t += twice(i)\nprint(t)\n";
    let snap = || Snapshot::new(World::Closed).with_file("p.cp", src);
    let all = Arc::new(All::default());
    let (plain, logged) = (Session::open(snap()), Session::logged(snap(), all.clone()));
    let seen = |s: &Session| {
        let passes = s.dump_passes("p.cp").unwrap_or_else(|_| panic!("builds"));
        let ir: Vec<(&str, Vec<(String, String)>)> = (passes.iter())
            .map(|(n, fs)| {
                (
                    *n,
                    fs.iter()
                        .map(|f| (f.item.clone(), f.text.clone()))
                        .collect(),
                )
            })
            .collect();
        let ir = format!("{ir:?}");
        let out = s.program("p.cp", &Entry::Program).map(|p| p.run("").output);
        (ir, out.ok())
    };
    assert_eq!(seen(&plain), seen(&logged));
    assert!(*all.0.lock().unwrap() > 0, "the sink saw no event");
}

/// Every query that holds an answer for a program, built or refused, shows its keys, values and
/// reads by parts: no `Debug` text reaches an agent (signals.query).
#[test]
fn every_held_answer_shows_by_parts() {
    let ok = "struct P:\n    a: Int\n    b: Str\nconst K = 3\nfn pick<T: Clone>(xs: List<T>, i: Int) -> T = xs[i].clone()\nfn main():\n    var q = []\n    q.push(P(K, \"x\"))\n    let f = x => x + K\n    print(f(pick([1, 2], 1)), q.len)\nmain()\n";
    let bad = "fn main():\n    let x: Int = \"no\"\n    print(x)\nmain()\n";
    for src in [ok, bad] {
        let s = Session::open(Snapshot::new(World::Closed).with_file("p.cp", src));
        let Err(names) = s.query("p.cp", "") else {
            panic!("no query is named ``")
        };
        assert!(names.len() > 20, "{names:?}");
        let mut reads = 0;
        for name in names {
            let Ok(rows) = s.query("p.cp", name) else {
                panic!("{name} listed")
            };
            for r in rows {
                reads += r.read.len();
                let read = r.read.iter().map(|(n, k)| format!("{n} {}", k.text()));
                for t in [r.key.text(), r.value.text()].into_iter().chain(read) {
                    let debug = ["Some(", "{ ", "Shared<", "Arc<", "debug="];
                    assert!(!debug.iter().any(|d| t.contains(d)), "{name}: {t}");
                }
            }
        }
        assert!(reads > 0);
    }
}

#[test]
fn a_db_error_is_an_internal_error_not_a_clean_file() {
    let e = cpl_db::db::DbError::Table { of: "front" };
    let said = crate::host::said(Err(&e));
    let [(_, d)] = &said[..] else {
        panic!("{said:?}")
    };
    assert_eq!(d.code, cpl_diag::codes::INTERNAL);
}
