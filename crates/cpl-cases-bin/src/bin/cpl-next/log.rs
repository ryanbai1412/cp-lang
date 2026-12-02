//! `--log TOPIC[=LEVEL][@ITEM],...`: which compiler events `cpl-next` prints to stderr: one
//! `cpl-log/1` JSON object per line after a `cpl-id/1` identity line, or with `--text` the same
//! events indented for a person (plan/next/design/signals.md 1a, 4.2). `all` is every topic; the level defaults to `debug`;
//! `ITEM` matches the event's item, `*` standing for any run of characters. At most
//! `--log-limit N` events print (default 10000); the last line, a `cpl-end/1` record, counts what
//! printed and what the limit dropped.
use cpl_next_base::log::{Event, Level, Sink, Topic, Val};
use cpl_next_ir::run::RunLog;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

/// What `--log` prints by default before it drops events, so one call stays readable.
const LIMIT: usize = 10_000;

struct Filter {
    /// `None` for `all`.
    topic: Option<Topic>,
    level: Level,
    item: Option<String>,
}

pub struct Shown {
    filters: Vec<Filter>,
    json: bool,
    depth: AtomicUsize,
    limit: usize,
    printed: AtomicUsize,
    dropped: AtomicUsize,
}

/// The process's one sink, made from its arguments the first time it is asked for.
static SINK: OnceLock<Option<Arc<Shown>>> = OnceLock::new();

/// Exits with `code` after the sink's `cpl-end/1` record: every exit goes through here.
pub fn exit(code: i32) -> ! {
    if let Some(s) = SINK.get().and_then(Option::as_ref) {
        let _ = writeln!(std::io::stderr().lock(), "{}", s.end());
    }
    std::process::exit(code)
}

/// The sink `args` ask for, or `None` without `--log`. A topic or level that doesn't exist
/// exits with the list of both.
pub fn sink(args: &[String]) -> Option<Arc<Shown>> {
    SINK.get_or_init(|| made(args)).clone()
}

/// Each fn's label, by index, in the program `cpl-next` built (`Session::labels`).
static LABELS: OnceLock<Arc<[String]>> = OnceLock::new();

/// Under `--log`, keeps `labels()` for the runs to report each fn by.
pub fn label_with(args: &[String], labels: impl FnOnce() -> Arc<[String]>) {
    if sink(args).is_some() {
        LABELS.get_or_init(labels);
    }
}

/// The sink as a run reports to it (`RunInput::log`), each fn by the label `label_with` kept.
pub fn run_log(args: &[String]) -> Option<RunLog> {
    let sink = sink(args)? as Arc<dyn Sink + Send + Sync>;
    let labels = LABELS.get().cloned().unwrap_or_else(|| Arc::from([]));
    Some(RunLog { sink, labels })
}

fn made(args: &[String]) -> Option<Arc<Shown>> {
    let specs = (0..args.len())
        .filter(|&i| args[i] == "--log")
        .filter_map(|i| args.get(i + 1));
    let mut filters = Vec::new();
    for part in specs.flat_map(|s| s.split(',')) {
        filters.push(parse(part).unwrap_or_else(|e| {
            eprintln!("cpl-next: --log {part}: {e}\n{}", help());
            std::process::exit(2)
        }));
    }
    let json = !args.iter().any(|a| a == "--text");
    let at = args.iter().position(|a| a == "--log-limit");
    let limit = match at.map(|i| args.get(i + 1).and_then(|n| n.parse().ok())) {
        None => LIMIT,
        Some(Some(n)) => n,
        Some(None) => {
            eprintln!("cpl-next: --log-limit takes a count");
            std::process::exit(2)
        }
    };
    if json && !filters.is_empty() {
        let id = format!(
            "{{\"schema\":\"cpl-id/1\",\"build\":\"{}\"}}",
            env!("CPL_BUILD_ID")
        );
        let _ = writeln!(std::io::stderr().lock(), "{id}");
    }
    (!filters.is_empty()).then(|| Arc::new(Shown::new(filters, json, limit)))
}

impl Shown {
    fn new(filters: Vec<Filter>, json: bool, limit: usize) -> Shown {
        Shown {
            filters,
            json,
            depth: AtomicUsize::new(0),
            limit,
            printed: AtomicUsize::new(0),
            dropped: AtomicUsize::new(0),
        }
    }

    /// The last line: how many events printed, how many the limit dropped, and how to see them.
    fn end(&self) -> String {
        let (printed, dropped) = (
            self.printed.load(Ordering::Relaxed),
            self.dropped.load(Ordering::Relaxed),
        );
        let next = "narrow with --log TOPIC@ITEM, or raise --log-limit";
        match self.json {
            true => format!(
                "{{\"schema\":\"cpl-end/1\",\"records\":{printed},\"dropped\":{dropped},\"limit\":{},\"next\":{}}}",
                self.limit,
                quote(if dropped > 0 { next } else { "" })
            ),
            false => format!("[end] {printed} events, {dropped} dropped (limit {})", self.limit),
        }
    }
}

/// Whether `--log` asks for diagnostics' compiler lines.
pub fn diag(args: &[String]) -> bool {
    sink(args).is_some_and(|s| s.wants(Topic::Diag, Level::Info))
}

fn parse(part: &str) -> Result<Filter, String> {
    let (rest, item) = match part.split_once('@') {
        Some((r, i)) => (r, Some(i.to_string())),
        None => (part, None),
    };
    let (name, level) = match rest.split_once('=') {
        Some((n, l)) => (n, Level::named(l).ok_or(format!("no level `{l}`"))?),
        None => (rest, Level::Debug),
    };
    let topic = match name {
        "all" => None,
        n => Some(Topic::named(n).ok_or(format!("no topic `{n}`"))?),
    };
    Ok(Filter { topic, level, item })
}

fn help() -> String {
    let topics: Vec<String> = (Topic::ALL.iter())
        .map(|t| format!("  {:<6} {}", t.name(), t.about()))
        .collect();
    let levels: Vec<&str> = Level::ALL.iter().map(|l| l.name()).collect();
    format!(
        "topics (or `all`):\n{}\nlevels: {}",
        topics.join("\n"),
        levels.join(", ")
    )
}

/// Whether `s` matches `p`, where `*` in `p` matches any run of characters.
pub(crate) fn glob(p: &str, s: &str) -> bool {
    match p.split_once('*') {
        None => p == s,
        Some((head, tail)) => s.strip_prefix(head).is_some_and(|rest| {
            (0..=rest.len())
                .filter(|&i| rest.is_char_boundary(i))
                .any(|i| glob(tail, &rest[i..]))
        }),
    }
}

impl Filter {
    fn wants(&self, t: Topic, l: Level) -> bool {
        self.topic.is_none_or(|ft| ft == t) && l <= self.level
    }
}

impl Sink for Shown {
    fn on(&self, t: Topic, l: Level, item: Option<&str>) -> bool {
        let named =
            |f: &Filter| (f.item.as_deref()).is_none_or(|p| item.is_some_and(|i| glob(p, i)));
        self.filters.iter().any(|f| f.wants(t, l) && named(f))
    }

    fn wants(&self, t: Topic, l: Level) -> bool {
        self.filters.iter().any(|f| f.wants(t, l))
    }

    fn emit(&self, e: &Event<'_>) {
        if self.printed.fetch_add(1, Ordering::Relaxed) >= self.limit {
            self.printed.fetch_sub(1, Ordering::Relaxed);
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let depth = self.depth.load(Ordering::Relaxed);
        let line = if self.json {
            json(e, depth)
        } else {
            text(e, depth)
        };
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }

    fn scope(&self, open: bool) {
        match open {
            true => self.depth.fetch_add(1, Ordering::Relaxed),
            false => self.depth.fetch_sub(1, Ordering::Relaxed),
        };
    }
}

fn text(e: &Event<'_>, depth: usize) -> String {
    let item = e.item.map_or(String::new(), |i| format!(" {i}:"));
    let fields: String = e.fields.iter().map(|(k, v)| format!(" {k}={v}")).collect();
    let o = e.origin.0;
    format!(
        "{}[{}.{}]{item} {}{fields}  ({}:{})",
        "  ".repeat(depth),
        e.topic.name(),
        e.level.name(),
        e.what,
        o.file(),
        o.line()
    )
}

fn json(e: &Event<'_>, depth: usize) -> String {
    let fields: Vec<String> = (e.fields.iter())
        .map(|(k, v)| format!("{}:{}", quote(k), val(v)))
        .collect();
    let o = e.origin.0;
    format!(
        "{{\"schema\":\"cpl-log/1\",\"topic\":{},\"level\":{},\"item\":{},\"what\":{},\"fields\":{{{}}},\"origin\":{},\"depth\":{depth}}}",
        quote(e.topic.name()),
        quote(e.level.name()),
        e.item.map_or("null".to_string(), quote),
        quote(e.what),
        fields.join(","),
        quote(&format!("{}:{}", o.file(), o.line()))
    )
}

/// A field's value as JSON: a number or bool as itself, anything else a string.
pub(crate) fn val(v: &Val<'_>) -> String {
    match v {
        Val::Int(n) => n.to_string(),
        Val::Bool(b) => b.to_string(),
        v => quote(&v.to_string()),
    }
}

pub(crate) fn quote(s: &str) -> String {
    let mut o = String::from('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if u32::from(c) < 0x20 => o.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_next_base::msg::Origin;

    fn shown(spec: &str) -> Shown {
        let filters = spec.split(',').map(|p| parse(p).unwrap()).collect();
        Shown::new(filters, false, LIMIT)
    }

    #[test]
    fn the_limit_drops_events_and_the_end_record_counts_them() {
        let filters = vec![parse("all").unwrap()];
        let s = Shown::new(filters, true, 2);
        for _ in 0..5 {
            s.emit(&Event {
                topic: Topic::Link,
                level: Level::Debug,
                item: None,
                what: "x",
                fields: &[],
                origin: Origin(std::panic::Location::caller()),
            });
        }
        let end = s.end();
        assert!(
            end.contains("\"records\":2,\"dropped\":3,\"limit\":2"),
            "{end}"
        );
        assert!(end.contains("--log-limit"), "{end}");
    }

    #[test]
    fn filters_select_by_topic_level_and_item() {
        let s = shown("own=debug@Heap.*,query=trace");
        assert!(s.on(Topic::Own, Level::Debug, Some("Heap.pop")));
        assert!(!s.on(Topic::Own, Level::Trace, Some("Heap.pop")));
        assert!(!s.on(Topic::Own, Level::Debug, Some("List.pop")));
        assert!(!s.on(Topic::Own, Level::Debug, None));
        assert!(s.wants(Topic::Own, Level::Info));
        assert!(s.on(Topic::Query, Level::Trace, Some("anything")));
        assert!(!s.wants(Topic::Unify, Level::Info));
        assert!(shown("all").on(Topic::Unify, Level::Debug, None));
    }

    #[test]
    fn unknown_names_are_errors() {
        assert!(parse("nope").is_err());
        assert!(parse("own=loud").is_err());
    }

    #[test]
    fn globs_match_any_run() {
        assert!(glob("a*c", "abbc") && glob("*", "") && glob("a*", "a"));
        assert!(!glob("a*c", "abd") && !glob("ab", "abc"));
    }

    #[test]
    fn json_lines_carry_the_schema_and_escape_text() {
        let fields = [("var", Val::Str("x\"y")), ("n", Val::Int(2))];
        let e = Event {
            topic: Topic::Own,
            level: Level::Debug,
            item: Some("main"),
            what: "lend born",
            fields: &fields,
            origin: Origin::here(),
        };
        let j = json(&e, 1);
        assert!(
            j.starts_with("{\"schema\":\"cpl-log/1\",\"topic\":\"own\""),
            "{j}"
        );
        assert!(j.contains("\"fields\":{\"var\":\"x\\\"y\",\"n\":2}"), "{j}");
        assert!(text(&e, 1).starts_with("  [own.debug] main: lend born var=x\"y n=2  ("));
    }
}
