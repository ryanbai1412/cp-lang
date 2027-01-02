//! `cpl-dev perf FILE [--by stage|query|key] [--limit N] [--text]`: where FILE's build spends its
//! time (signals.md 7a); with `--run [--input F]`, where one run of it on the engine does, one
//! row per fn (`query` "call", `key` the fn's label) by default; a recursive fn's total counts
//! its outermost calls, and each time includes the cost of reading the clock per call. Otherwise one `cpl-perf/1` record per query (or per stage, or per key), most own
//! time first; each query names its stage (`Query::STAGE`). `self_us` is a computation less the queries it computed inside it, `total_us` includes
//! them, `hits` counts answers read from the memo table. The build runs on one thread so own
//! times add up to the build; naming each key is counted in the caller's own time. The end
//! record carries the wall time, the process's peak memory (`peak_kb`) and, for a build, what
//! the program grew into (`insts`, `widest`, `fns`, `cpp_bytes`); the C++ emission is timed
//! as stage `emit`. `--mem` charges each row `grew_kb`, how far the peak rose while its own code
//! ran (rows add up to the build's rise), at the cost of reading `/proc` at each scope's edges.
//! With `--edit F`, FILE is built once untimed and then F's text, put in FILE's place, is built
//! timed on the same database: the work one edit costs (check bench.keystroke).
//! The end record separates workspace setup (including std), applying the measured text,
//! building it and emitting C++. Only build and emission are inside `wall_us`.
//! `decls_self_us` is the declaration queries' share, even when the row limit hides them.
//! The clock is read here, in the driver: stages read none.
use crate::cli::{self, judged, std_in_use};
use crate::log::{exit, quote, val};
use crate::out::{limit, Out};
use cpl_api::dev::{Build, DbSetup, Grown, Program};
use cpl_api::{Change, Config, FileId, Snapshot, Workspace};
use cpl_base::log::{Event, Level, Sink, Topic, Val};
use cpl_base::tool::World;
use cpl_ir::run::RunLog;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const LIMIT: usize = 30;

type Key = (String, String);

#[derive(Default, Clone, Copy)]
struct Cost {
    computes: u64,
    hits: u64,
    self_us: u128,
    total_us: u128,
    grew_kb: u64,
}

struct Frame {
    key: Key,
    start: Instant,
    inner: u128,
    grew: u64,
}

thread_local! {
    /// The query whose scope opens next on this thread: its event comes just before.
    static PENDING: RefCell<Option<Key>> = const { RefCell::new(None) };
    static STACK: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
    /// The process's peak memory when it was last read, with `--mem`.
    static PEAK: RefCell<u64> = const { RefCell::new(0) };
}

/// This process's peak resident memory so far in kilobytes (`VmHWM`), 0 where `/proc` doesn't say.
fn peak_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find(|l| l.starts_with("VmHWM:"));
    line.and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0)
}

/// How far the peak rose since the last call.
fn peak_rise() -> u64 {
    let now = peak_kb();
    PEAK.with(|p| now.saturating_sub(std::mem::replace(&mut *p.borrow_mut(), now)))
}

/// A sink that prints nothing and times each scope of one topic: a query's computation, or
/// with `--run` a fn call.
pub(crate) struct Timed {
    topic: Topic,
    /// Whether to read the peak memory at each scope's edges, to charge each row its rise.
    mem: bool,
    rows: Mutex<BTreeMap<Key, Cost>>,
    stages: Mutex<BTreeMap<String, String>>,
}

impl Timed {
    pub(crate) fn new(topic: Topic, mem: bool) -> Timed {
        if mem {
            peak_rise();
        }
        Timed {
            topic,
            mem,
            rows: Mutex::default(),
            stages: Mutex::default(),
        }
    }

    /// Drops every row so far, so the rows after count only what follows.
    pub(crate) fn forget(&self) {
        self.rows.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// The own time of every query of `stage` so far, in microseconds.
    pub(crate) fn stage_us(&self, stage: &str) -> u128 {
        let stages = self.stages.lock().unwrap_or_else(|e| e.into_inner());
        let rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        (rows.iter())
            .filter(|((q, _), _)| stages.get(q).is_some_and(|s| s == stage))
            .map(|(_, c)| c.self_us)
            .sum()
    }

    fn add(&self, key: Key, f: impl FnOnce(&mut Cost)) {
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        f(rows.entry(key).or_default());
    }
}

impl Sink for Timed {
    fn on(&self, t: Topic, _: Level, _: Option<&str>) -> bool {
        t == self.topic
    }

    fn wants(&self, t: Topic, _: Level) -> bool {
        t == self.topic
    }

    fn emit(&self, e: &Event<'_>) {
        let hit = (e.fields.iter()).any(|(k, v)| *k == "hit" && matches!(v, Val::Bool(true)));
        let stage = match e.fields.iter().find(|(k, _)| *k == "stage") {
            Some((_, v)) => Some(v.to_string()),
            None => (self.topic == Topic::Run).then(|| "run".to_string()),
        };
        if let Some(stage) = stage {
            let mut stages = self.stages.lock().unwrap_or_else(|e| e.into_inner());
            stages.entry(e.what.to_string()).or_insert(stage);
        }
        let parts = (e
            .fields
            .iter()
            .filter(|(k, _)| !["hit", "stage", "depth"].contains(k)))
        .map(|(k, v)| format!(" {k}={}", val(v)));
        let key = (
            e.what.to_string(),
            format!("{}{}", e.item.unwrap_or(""), parts.collect::<String>()),
        );
        match hit {
            true => self.add(key, |c| c.hits += 1),
            false => PENDING.with(|p| *p.borrow_mut() = Some(key)),
        }
    }

    fn scope(&self, open: bool) {
        if open {
            let key = PENDING
                .with(|p| p.borrow_mut().take())
                .unwrap_or_else(|| ("?".into(), String::new()));
            let rise = if self.mem { peak_rise() } else { 0 };
            let start = Instant::now();
            return STACK.with(|s| {
                let mut s = s.borrow_mut();
                if let Some(parent) = s.last_mut() {
                    parent.grew += rise;
                }
                s.push(Frame {
                    key,
                    start,
                    inner: 0,
                    grew: 0,
                })
            });
        }
        let Some(mut f) = STACK.with(|s| s.borrow_mut().pop()) else {
            return;
        };
        if self.mem {
            f.grew += peak_rise();
        }
        let total = f.start.elapsed().as_micros();
        // A recursive call's time is already in its outer call's total: count it once.
        let outer = STACK.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(parent) = s.last_mut() {
                parent.inner += total;
            }
            s.iter().any(|g| g.key == f.key)
        });
        self.add(f.key, |c| {
            c.computes += 1;
            c.self_us += total.saturating_sub(f.inner);
            c.total_us += if outer { 0 } else { total };
            c.grew_kb += f.grew;
        });
    }
}

#[derive(Clone, Copy, PartialEq)]
enum By {
    Stage,
    Query,
    Key,
}

/// The rows by stage (`(stage, "")`), by query (`(query, "")`) or by key, most own time first.
fn ranked(
    rows: &BTreeMap<Key, Cost>,
    stages: &BTreeMap<String, String>,
    by: By,
) -> Vec<(Key, Cost)> {
    let mut out: BTreeMap<Key, Cost> = BTreeMap::new();
    for ((q, k), c) in rows {
        let group = match by {
            By::Stage => (
                stages.get(q).cloned().unwrap_or_else(|| "?".into()),
                String::new(),
            ),
            By::Query => (q.clone(), String::new()),
            By::Key => (q.clone(), k.clone()),
        };
        let r = out.entry(group).or_default();
        r.computes += c.computes;
        r.hits += c.hits;
        r.self_us += c.self_us;
        r.total_us += c.total_us;
        r.grew_kb += c.grew_kb;
    }
    let mut out: Vec<(Key, Cost)> = out.into_iter().collect();
    out.sort_by(|a, b| b.1.self_us.cmp(&a.1.self_us).then_with(|| a.0.cmp(&b.0)));
    out
}

pub fn main(args: &[String]) {
    let usage = || -> ! {
        eprintln!(
            "usage: cpl-dev perf FILE [--by stage|query|key] [--run [--input F]] [--edit F] [--mem] [--limit N] [--text]"
        );
        exit(2)
    };
    let valued = |i: usize| {
        i > 0 && ["--limit", "--by", "--input", "--edit"].contains(&args[i - 1].as_str())
    };
    let pos: Vec<&String> = (args.iter().enumerate())
        .filter(|(i, a)| !a.starts_with("--") && !valued(*i))
        .map(|(_, a)| a)
        .collect();
    let run = args.iter().any(|a| a == "--run");
    let by = args
        .iter()
        .position(|a| a == "--by")
        .map(|i| args.get(i + 1).map(String::as_str));
    let by = match by {
        None if run => By::Key,
        None | Some(Some("query")) => By::Query,
        Some(Some("stage")) => By::Stage,
        Some(Some("key")) => By::Key,
        Some(_) => usage(),
    };
    let (&[path], Some(limit)) = (&pos[..], limit(args, LIMIT)) else {
        usage()
    };
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        exit(2)
    });
    let config = || judged(Config::new(World::Disk), args);
    let mem = args.iter().any(|a| a == "--mem");
    let mut size = Vec::new();
    let (timed, built, wall, trapped) = match run {
        true => {
            let ws = Workspace::new(config(), std_in_use(args));
            timed_run(args, cli::one_file(ws, path, &src), mem)
        }
        false => {
            let timed = Arc::new(Timed::new(Topic::Query, mem));
            let setup = DbSetup {
                threads: false,
                log: Some(timed.clone()),
            };
            let start = Instant::now();
            let mut ws = Workspace::with_db(config(), std_in_use(args), setup);
            let setup_us = start.elapsed().as_micros();
            let file = FileId::new(path);
            let mut set = |text: &str| {
                let text = text.into();
                let file = file.clone();
                ws.apply(vec![Change::SetText { file, text }]);
                ws.snapshot()
            };
            let edit = edited(args);
            if edit.is_some() {
                let snapshot = set(&src);
                let _ = cli::now(snapshot.build(&file, &Build::default()));
                timed.forget();
            }
            let apply = Instant::now();
            let snapshot = set(edit.as_deref().unwrap_or(&src));
            let apply_us = apply.elapsed().as_micros();
            let start = Instant::now();
            let program = cli::now(snapshot.build(&file, &Build::default())).ok();
            let build_us = start.elapsed().as_micros();
            if let Some(program) = &program {
                size = emitted(&timed, program, mem);
            }
            let wall = start.elapsed().as_micros();
            size.extend([
                ("setup_us", setup_us.to_string()),
                ("apply_us", apply_us.to_string()),
                ("build_us", build_us.to_string()),
                ("decls_self_us", timed.stage_us("decls").to_string()),
                ("emit_us", timed.stage_us("emit").to_string()),
            ]);
            (timed, program.is_some(), wall, false)
        }
    };
    let stages = timed
        .stages
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let rows = ranked(
        &timed.rows.lock().unwrap_or_else(|e| e.into_inner()),
        &stages,
        by,
    );
    let mut out = Out::new(args, limit);
    for ((q, k), c) in &rows {
        if !out.room() {
            continue;
        }
        let Cost {
            computes,
            hits,
            self_us,
            total_us,
            grew_kb,
        } = c;
        let (stage, query) = match by {
            By::Stage => (q.as_str(), None),
            _ => (stages.get(q).map_or("?", String::as_str), Some(q.as_str())),
        };
        let key = (by == By::Key).then_some(k.as_str());
        match out.json {
            true => println!(
                "{{\"schema\":\"cpl-perf/1\",\"stage\":{},\"query\":{},\"key\":{},\"self_us\":{self_us},\"total_us\":{total_us},\"computes\":{computes},\"hits\":{hits},\"grew_kb\":{}}}",
                quote(stage),
                query.map_or("null".into(), quote),
                key.map_or("null".into(), quote),
                if mem { grew_kb.to_string() } else { "null".into() },
            ),
            false => println!(
                "{self_us:>9}us self {total_us:>9}us total {computes:>6} computed {hits:>6} hits {}  {stage}{}{}",
                if mem { format!("{grew_kb:>7}kb grew") } else { String::new() },
                query.map_or(String::new(), |q| format!(" {q}")),
                key.map_or(String::new(), |k| format!(" {k}")),
            ),
        }
    }
    let next = match (by, out.dropped()) {
        (_, _) if run => format!("cpl-dev code {path} --item FN: what a slow fn's code does"),
        (By::Stage, _) => format!("cpl-dev perf {path}: the queries behind each stage"),
        (By::Query, _) => format!("cpl-dev perf {path} --by key: the keys behind each query; --log 'query=trace@ITEM': one key's tree"),
        (By::Key, 0) => String::new(),
        (By::Key, _) => "raise --limit".into(),
    };
    let own: u128 = rows.iter().map(|(_, c)| c.self_us).sum();
    let mut extra = vec![
        ("built", built.to_string()),
        ("trapped", trapped.to_string()),
        ("wall_us", wall.to_string()),
        ("self_us", own.to_string()),
        ("rows", rows.len().to_string()),
        ("peak_kb", peak_kb().to_string()),
    ];
    extra.extend(size);
    out.end(&extra, &next);
}

/// The text of `--edit F`, if given.
fn edited(args: &[String]) -> Option<String> {
    let at = args.iter().position(|a| a == "--edit")?;
    let Some(path) = args.get(at + 1) else {
        eprintln!("--edit needs a file");
        exit(2)
    };
    Some(std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        exit(2)
    }))
}

/// Emits `program`'s C++, timed as stage `emit`'s one query `cpp`, and what the program grew
/// into: its instances, the most of one generic item, its fns and the C++'s bytes.
fn emitted(timed: &Timed, program: &Program, mem: bool) -> Vec<(&'static str, String)> {
    let start = Instant::now();
    let cpp = crate::cli::printed(program.cpp());
    let took = start.elapsed().as_micros();
    let grew = if mem { peak_rise() } else { 0 };
    (timed.stages.lock().unwrap_or_else(|e| e.into_inner())).insert("cpp".into(), "emit".into());
    timed.add(("cpp".into(), String::new()), |c| {
        *c = Cost {
            computes: 1,
            self_us: took,
            total_us: took,
            grew_kb: grew,
            ..Cost::default()
        }
    });
    let Grown {
        insts,
        widest,
        fns,
        made,
    } = program.grown();
    vec![
        ("insts", insts.to_string()),
        ("widest", widest.to_string()),
        ("fns", fns.to_string()),
        ("made_copies", made.to_string()),
        ("cpp_bytes", cpp.len().to_string()),
    ]
}

/// Builds FILE untimed, then runs it once on the engine with `--input F` (or stdin) as its
/// input, timing each fn call: its rows, whether it built, the run's wall time and whether it
/// trapped. The program's output is kept, not printed.
fn timed_run(
    args: &[String],
    (snapshot, file): (Snapshot, FileId),
    mem: bool,
) -> (Arc<Timed>, bool, u128, bool) {
    let timed = Arc::new(Timed::new(Topic::Run, mem));
    let Ok(program) = cli::now(snapshot.build(&file, &Build::default())) else {
        return (timed, false, 0, false);
    };
    let at = args.iter().position(|a| a == "--input");
    let input = match at.map(|i| args.get(i + 1)) {
        Some(Some(f)) => std::fs::read(f).unwrap_or_else(|e| {
            eprintln!("{f}: {e}");
            exit(2)
        }),
        Some(None) => {
            eprintln!("cpl-dev perf: --input needs a file");
            exit(2)
        }
        None => {
            let mut b = Vec::new();
            let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut b);
            b
        }
    };
    let mut ri = program.input(&String::from_utf8_lossy(&input));
    ri.log = Some(RunLog {
        sink: timed.clone(),
        labels: cli::now(snapshot.built(&file, &Build::default())).labels(),
    });
    let start = Instant::now();
    let outcome = program.run_on(ri);
    (
        timed,
        true,
        start.elapsed().as_micros(),
        outcome.trap.is_some(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_base::msg::Origin;

    fn ev(s: &Timed, what: &'static str, item: &str, hit: bool) {
        let fields = [("stage", Val::Str("check")), ("hit", Val::Bool(hit))];
        let e = Event {
            topic: Topic::Query,
            level: Level::Trace,
            item: Some(item),
            what,
            fields: if hit { &fields } else { &fields[..1] },
            origin: Origin::here(),
        };
        s.emit(&e);
    }

    /// check signals.perf: one planted slow key among quick ones is the first row, by key, by
    /// query and by stage alike.
    #[test]
    fn a_planted_slow_key_ranks_first() {
        let s = Timed::new(Topic::Query, false);
        for (item, ms) in [("a", 0), ("slow", 30), ("b", 0), ("c", 1)] {
            ev(
                &s,
                if item == "slow" { "decl" } else { "body" },
                item,
                false,
            );
            s.scope(true);
            std::thread::sleep(std::time::Duration::from_millis(ms));
            s.scope(false);
        }
        let rows = s.rows.lock().unwrap();
        let stages = BTreeMap::from([("decl".to_string(), "decls".to_string())]);
        let first = |by| ranked(&rows, &stages, by)[0].0.clone();
        assert_eq!(first(By::Key), ("decl".into(), "slow".into()));
        assert_eq!(first(By::Query), ("decl".into(), String::new()));
        assert_eq!(first(By::Stage), ("decls".into(), String::new()));
    }

    /// The peak's rise is charged to the scope whose own code allocated, not to its parent.
    #[test]
    fn mem_charges_a_rise_to_the_scope_that_allocated() {
        let s = Timed::new(Topic::Run, true);
        ev(&s, "call", "outer", false);
        s.scope(true);
        ev(&s, "call", "inner", false);
        s.scope(true);
        let big = vec![1u8; 128 << 20];
        s.scope(false);
        s.scope(false);
        assert_eq!(big.iter().map(|&b| u64::from(b)).sum::<u64>(), 128 << 20);
        let rows = s.rows.lock().unwrap();
        let grew = |k: &str| rows[&("call".to_string(), k.to_string())].grew_kb;
        assert!(grew("inner") >= 100_000, "{}", grew("inner"));
        assert!(grew("outer") < 10_000, "{}", grew("outer"));
    }

    /// A run's calls are keyed by fn label alone, whatever their depth, under stage `run`, and a
    /// recursive call adds to its fn's own time but not again to its total.
    #[test]
    fn a_runs_calls_are_one_row_per_fn_at_any_depth() {
        let s = Timed::new(Topic::Run, false);
        for depth in [0, 1] {
            let fields = [("depth", Val::Int(depth))];
            s.emit(&Event {
                topic: Topic::Run,
                level: Level::Trace,
                item: Some("go"),
                what: "call",
                fields: &fields,
                origin: Origin::here(),
            });
            s.scope(true);
        }
        s.scope(false);
        s.scope(false);
        let rows = s.rows.lock().unwrap();
        let go = rows[&("call".to_string(), "go".to_string())];
        assert_eq!((rows.len(), go.computes), (1, 2));
        // The inner call is inside the outer one: its time is counted in the total once.
        assert_eq!(go.total_us, go.self_us);
        assert_eq!(s.stages.lock().unwrap()["call"], "run");
    }

    #[test]
    fn own_time_leaves_out_the_queries_computed_inside() {
        let s = Timed::new(Topic::Query, false);
        ev(&s, "outer", "a", false);
        s.scope(true);
        std::thread::sleep(std::time::Duration::from_millis(2));
        ev(&s, "inner", "b", false);
        s.scope(true);
        std::thread::sleep(std::time::Duration::from_millis(50));
        s.scope(false);
        ev(&s, "inner", "b", true);
        s.scope(false);
        let stages = s.stages.lock().unwrap().clone();
        let rows = ranked(&s.rows.lock().unwrap(), &stages, By::Query);
        let get = |q: &str| rows.iter().find(|r| r.0 .0 == q).unwrap().1;
        let (o, i) = (get("outer"), get("inner"));
        assert_eq!((o.computes, i.computes, i.hits), (1, 1, 1));
        assert!(i.self_us >= 50_000 && i.total_us == i.self_us);
        assert_eq!(o.total_us - o.self_us, i.total_us);
        assert!(o.self_us >= 2_000);
        assert_eq!(rows[0].0 .0, "inner", "most own time first");
        let staged = ranked(&s.rows.lock().unwrap(), &stages, By::Stage);
        assert_eq!(staged.len(), 1);
        assert_eq!(
            (staged[0].0 .0.as_str(), staged[0].1.self_us),
            ("check", o.self_us + i.self_us)
        );
    }
}
