//! What a logged build says: query keys, traced choices and runs (signals.md 4.2).
use super::*;
use std::sync::Mutex;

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
    let s = Opened::logged(src, keep.clone());
    let out = s.program().map(|p| p.run("").output);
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
    let s = Opened::new(src);
    let Ok(p) = s.program() else { panic!("builds") };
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
    let s = Opened::logged(src, keep.clone());
    let out = s.program().map(|p| p.run("").output);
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
    let s = Opened::logged(src, keep.clone());
    let out = s.program().map(|p| p.run("").output);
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
            "main local name=q ty=List<(Int, Int)> by=q.push((1, 0))",
        ]
    );
}

/// Each bound the solver takes up is traced with what became of it, so one met by mistake as
/// a bound met before shows (fuzz seed 76: `List(List(xs))` left its items an error).
#[test]
fn each_conversion_bound_is_met_on_its_own() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Check));
    let src = "let l2 = [1, 2]\nlet l3 = List(l2)\nlet l4 = List(l3)\nprint(l4)\n";
    let s = Opened::logged(src, keep.clone());
    let out = s.program().map(|p| p.run("").output);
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
    let s = Opened::logged(src, keep.clone());
    let out = s.program().map(|p| p.run("").output);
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
    let s = Opened::new(src);
    let Ok(p) = s.program() else { panic!("builds") };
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
fn optimizer_logs_and_limits_follow_program_order_even_on_cache_hits() {
    let keep = Arc::new(Keep(Mutex::default(), cpl_base::log::Topic::Opt));
    let db = host::db_with(false, Some(keep.clone()));
    host::set_std(&db, &host::std_texts(None)).unwrap();
    let src = "fn twice(n: Int) -> Int = n + n\nprint(twice(2))\n";
    let root = program(&db, src, &Roots::std());
    let build = Build::program(None, Checks::CHECKED);
    let run = |limit| {
        let c = crate::compile(&db, &root, false, &build, limit).unwrap();
        let log = std::mem::take(&mut keep.0.lock().unwrap().0);
        (c, log)
    };
    let (full, log) = run(None);
    let count = || db.computed()["optimized_instance"];
    let before = count();
    assert!(before > 0);
    let (again, replayed) = run(Some(usize::MAX));
    assert_eq!(count(), before);
    assert_eq!(again.opt, full.opt);
    assert_eq!(log, replayed);
    assert!(log
        .iter()
        .any(|s| s.starts_with("twice rewrites pass=last ")));

    let passes = cpl_opt::optimize_passes(&full.canon, &full.prog);
    let width = cpl_opt::PASSES.len();
    let twice = full.canon.iter().position(|f| f.name == "twice").unwrap();
    for n in [
        0,
        twice * width,
        twice * width + 1,
        (twice + 1) * width - 1,
        (twice + 1) * width,
    ] {
        let (limited, log) = run(Some(n));
        for (i, f) in limited.opt.iter().enumerate() {
            let end = n.saturating_sub(i * width).min(width);
            let expected = if end == 0 {
                &full.canon[i]
            } else {
                &passes[i][end - 1].1
            };
            assert_eq!(f, expected, "limit {n}, instance {i}");
        }
        assert_eq!(
            log.iter()
                .any(|s| s.starts_with("twice pass pass=forward ")),
            n >= (twice + 1) * width
        );
    }
}

#[test]
fn the_last_pass_dumped_is_the_optimized_ir() {
    let src = "fn twice(n: Int) -> Int:\n    let a = n + n\n    a\nvar t = 0\nfor i in 0..3:\n    t += twice(i)\nprint(t)\n";
    let s = Opened::new(src);
    let Ok(passes) = s.built().dump_passes() else {
        panic!("builds")
    };
    let names: Vec<&str> = passes.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names,
        ["facts", "localize", "borrow", "last", "fold", "forward"]
    );
    let Ok(opt) = s.built().dump(IrStage::Optimized) else {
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
    let all = Arc::new(All::default());
    let (plain, logged) = (Opened::new(src), Opened::logged(src, all.clone()));
    let seen = |s: &Opened| {
        let passes = s.built().dump_passes().unwrap_or_else(|_| panic!("builds"));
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
        let out = s.program().map(|p| p.run("").output);
        (ir, out.ok())
    };
    assert_eq!(seen(&plain), seen(&logged));
    assert!(*all.0.lock().unwrap() > 0, "the sink saw no event");
}

/// The count and inspection APIs key by name. Two types sharing one
/// name would leave the reported answer up to hash table iteration order.
#[test]
fn top_level_value_queries_have_distinct_names() {
    let s = Opened::new("let answer = 42\nfn get() -> Int = answer\nprint(get())\n");
    let names = s.query("").expect_err("no query has an empty name");
    assert!(names.contains(&"top_value_read"));
    assert!(names.contains(&"top_value_type_read"));
    for pair in names.windows(2) {
        assert_ne!(pair[0], pair[1], "duplicate query name");
    }
}

/// Every query that holds an answer for a program, built or refused, shows its keys, values and
/// reads by parts: no `Debug` text reaches an agent (signals.query).
#[test]
fn every_held_answer_shows_by_parts() {
    let ok = "struct P:\n    a: Int\n    b: Str\nconst K = 3\nfn pick<T: Clone>(xs: List<T>, i: Int) -> T = xs[i].clone()\nfn main():\n    var q = []\n    q.push(P(K, \"x\"))\n    let f = x => x + K\n    print(f(pick([1, 2], 1)), q.len)\nmain()\n";
    let bad = "fn main():\n    let x: Int = \"no\"\n    print(x)\nmain()\n";
    for src in [ok, bad] {
        let s = Opened::new(src);
        let Err(names) = s.query("") else {
            panic!("no query is named ``")
        };
        assert!(names.len() > 20, "{names:?}");
        let mut reads = 0;
        for name in names {
            let Ok(rows) = s.query(name) else {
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

/// Link runs inside the `program` query, which runs for a broken file too, so the contract that
/// link sees only a program that checked clean is held by the driver: a broken file makes no
/// instance (no `link` event).
#[test]
fn link_never_runs_on_a_program_with_errors() {
    use cpl_base::log::{Event, Level, Sink, Topic};
    #[derive(Default)]
    struct Keep(Mutex<usize>);
    impl Sink for Keep {
        fn on(&self, topic: Topic, _: Level, _: Option<&str>) -> bool {
            topic == Topic::Link
        }
        fn wants(&self, topic: Topic, _: Level) -> bool {
            topic == Topic::Link
        }
        fn emit(&self, _: &Event<'_>) {
            *self.0.lock().unwrap() += 1;
        }
    }
    let linked = |src: &str| {
        let keep = Arc::new(Keep::default());
        let s = Opened::logged(src, keep.clone());
        let built = s.program().is_ok();
        let events = *keep.0.lock().unwrap();
        (built, events)
    };
    let clean = "struct P(a: Int, b: Int)\nfn n<T>(x: T) -> Int:\n    var k = 0\n    for _ in fields(x): k += 1\n    k\nprint(n(P(1, 2)))\n";
    let (built, events) = linked(clean);
    assert!(
        built && events > 0,
        "clean: built {built}, {events} link events"
    );
    let (built, events) = linked(&format!("{clean}var n: Int = \"one\"\n"));
    assert_eq!((built, events), (false, 0), "broken");
}

/// Closure sets are solved again only where an answer they read grew, so sets that read one
/// another down many calls link in steps near their count, not in rounds that multiply down
/// the calls: `SeqFold` took 750k steps and 17 s to link when each fixpoint restarted.
#[test]
fn slow_closure_sets_solve_each_only_where_what_it_read_grew() {
    use cpl_base::log::{Event, Level, Sink, Topic};
    #[derive(Default)]
    struct Steps(Mutex<usize>);
    impl Sink for Steps {
        fn on(&self, topic: Topic, _: Level, _: Option<&str>) -> bool {
            topic == Topic::Link
        }
        fn wants(&self, topic: Topic, _: Level) -> bool {
            topic == Topic::Link
        }
        fn emit(&self, e: &Event<'_>) {
            if e.what == "sets.step" {
                *self.0.lock().unwrap() += 1;
            }
        }
    }
    let path = "../../spec/conformance/std-lazy/seq-fold-bulk-edits-match-brute.cp";
    let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path));
    let steps = Arc::new(Steps::default());
    let s = Opened::logged(&src.unwrap(), steps.clone());
    assert!(s.program().is_ok());
    let steps = *steps.0.lock().unwrap();
    eprintln!("sets.step {steps}");
    assert!(steps < 20_000, "{steps} steps");
}
