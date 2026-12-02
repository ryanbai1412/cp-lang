//! `cpl-next perf FILE [--by query|key] [--limit N] [--text]`: where FILE's build spends its time
//! (signals.md 7a), one `cpl-perf/1` record per query (or per key with `--by key`), most own time
//! first. `self_us` is a computation less the queries it computed inside it, `total_us` includes
//! them, `hits` counts answers read from the memo table. The build runs on one thread so own
//! times add up to the build; naming each key is counted in the caller's own time. The end
//! record carries the wall time. The clock is read here, in the driver: stages read none.
use crate::cli::{judged, std_in_use};
use crate::log::{exit, quote, val};
use crate::out::{limit, Out};
use cpl_next::facade::{Entry, Session, Snapshot, World};
use cpl_next_base::log::{Event, Level, Sink, Topic, Val};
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
}

struct Frame {
    key: Key,
    start: Instant,
    inner: u128,
}

thread_local! {
    /// The query whose scope opens next on this thread: its event comes just before.
    static PENDING: RefCell<Option<Key>> = const { RefCell::new(None) };
    static STACK: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}

/// A sink that prints nothing and times each query scope.
#[derive(Default)]
struct Timed {
    rows: Mutex<BTreeMap<Key, Cost>>,
}

impl Timed {
    fn add(&self, key: Key, f: impl FnOnce(&mut Cost)) {
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        f(rows.entry(key).or_default());
    }
}

impl Sink for Timed {
    fn on(&self, t: Topic, _: Level, _: Option<&str>) -> bool {
        t == Topic::Query
    }

    fn wants(&self, t: Topic, _: Level) -> bool {
        t == Topic::Query
    }

    fn emit(&self, e: &Event<'_>) {
        let hit = (e.fields.iter()).any(|(k, v)| *k == "hit" && matches!(v, Val::Bool(true)));
        let parts =
            (e.fields.iter().filter(|(k, _)| *k != "hit")).map(|(k, v)| format!(" {k}={}", val(v)));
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
            let start = Instant::now();
            return STACK.with(|s| {
                s.borrow_mut().push(Frame {
                    key,
                    start,
                    inner: 0,
                })
            });
        }
        let Some(f) = STACK.with(|s| s.borrow_mut().pop()) else {
            return;
        };
        let total = f.start.elapsed().as_micros();
        STACK.with(|s| {
            if let Some(parent) = s.borrow_mut().last_mut() {
                parent.inner += total;
            }
        });
        self.add(f.key, |c| {
            c.computes += 1;
            c.self_us += total.saturating_sub(f.inner);
            c.total_us += total;
        });
    }
}

/// The rows by query (`key` empty) or by key, most own time first.
fn ranked(rows: &BTreeMap<Key, Cost>, by_key: bool) -> Vec<(Key, Cost)> {
    let mut out: BTreeMap<Key, Cost> = BTreeMap::new();
    for ((q, k), c) in rows {
        let r = out
            .entry((q.clone(), if by_key { k.clone() } else { String::new() }))
            .or_default();
        r.computes += c.computes;
        r.hits += c.hits;
        r.self_us += c.self_us;
        r.total_us += c.total_us;
    }
    let mut out: Vec<(Key, Cost)> = out.into_iter().collect();
    out.sort_by(|a, b| b.1.self_us.cmp(&a.1.self_us).then_with(|| a.0.cmp(&b.0)));
    out
}

pub fn main(args: &[String]) {
    let usage = || -> ! {
        eprintln!("usage: cpl-next perf FILE [--by query|key] [--limit N] [--text]");
        exit(2)
    };
    let valued = |i: usize| i > 0 && ["--limit", "--by"].contains(&args[i - 1].as_str());
    let pos: Vec<&String> = (args.iter().enumerate())
        .filter(|(i, a)| !a.starts_with("--") && !valued(*i))
        .map(|(_, a)| a)
        .collect();
    let by = args
        .iter()
        .position(|a| a == "--by")
        .map(|i| args.get(i + 1).map(String::as_str));
    let by_key = match by {
        None | Some(Some("query")) => false,
        Some(Some("key")) => true,
        Some(_) => usage(),
    };
    let (&[path], Some(limit)) = (&pos[..], limit(args, LIMIT)) else {
        usage()
    };
    let src = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        exit(2)
    });
    let snapshot = std_in_use(Snapshot::new(World::Disk), args).with_file(path, &src);
    let timed = Arc::new(Timed::default());
    let session = Session::timed(judged(snapshot, args), timed.clone());
    let start = Instant::now();
    let built = session.program(path, &Entry::Program).is_ok();
    let wall = start.elapsed().as_micros();
    let rows = ranked(
        &timed.rows.lock().unwrap_or_else(|e| e.into_inner()),
        by_key,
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
        } = c;
        match out.json {
            true => println!(
                "{{\"schema\":\"cpl-perf/1\",\"query\":{},\"key\":{},\"self_us\":{self_us},\"total_us\":{total_us},\"computes\":{computes},\"hits\":{hits}}}",
                quote(q),
                if by_key { quote(k) } else { "null".into() }
            ),
            false => println!("{self_us:>9}us self {total_us:>9}us total {computes:>6} computed {hits:>6} hits  {q}{}", if by_key { format!(" {k}") } else { String::new() }),
        }
    }
    let next = match (by_key, out.dropped()) {
        (false, _) => format!("cpl-next perf {path} --by key: the keys behind each query; --log 'query=trace@ITEM': one key's tree"),
        (true, 0) => String::new(),
        (true, _) => "raise --limit".into(),
    };
    let own: u128 = rows.iter().map(|(_, c)| c.self_us).sum();
    let extra = [
        ("built", built.to_string()),
        ("wall_us", wall.to_string()),
        ("self_us", own.to_string()),
        ("rows", rows.len().to_string()),
    ];
    out.end(&extra, &next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_next_base::msg::Origin;

    fn ev(s: &Timed, what: &'static str, item: &str, hit: bool) {
        let fields = [("hit", Val::Bool(hit))];
        let e = Event {
            topic: Topic::Query,
            level: Level::Trace,
            item: Some(item),
            what,
            fields: if hit { &fields } else { &[] },
            origin: Origin::here(),
        };
        s.emit(&e);
    }

    #[test]
    fn own_time_leaves_out_the_queries_computed_inside() {
        let s = Timed::default();
        ev(&s, "outer", "a", false);
        s.scope(true);
        std::thread::sleep(std::time::Duration::from_millis(2));
        ev(&s, "inner", "b", false);
        s.scope(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
        s.scope(false);
        ev(&s, "inner", "b", true);
        s.scope(false);
        let rows = ranked(&s.rows.lock().unwrap(), false);
        let get = |q: &str| rows.iter().find(|r| r.0 .0 == q).unwrap().1;
        let (o, i) = (get("outer"), get("inner"));
        assert_eq!((o.computes, i.computes, i.hits), (1, 1, 1));
        assert!(i.self_us >= 5_000 && i.total_us == i.self_us);
        assert_eq!(o.total_us - o.self_us, i.total_us);
        assert!(o.self_us >= 2_000);
        assert_eq!(rows[0].0 .0, "inner", "most own time first");
    }
}
