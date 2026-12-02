//! Structured events (plan/next/design/signals.md section 4.2). A stage emits through the
//! [`Log`] it is handed; the driver's [`Sink`] decides what is shown and how. Nothing here
//! reads the environment, prints or keeps global state, and emitting never changes an answer.
//!
//! Emit with [`ev!`](crate::ev): `ev!(log, Own, Debug, "lend born", var = x, srcs = n)`. The
//! fields are evaluated only when the sink wants the event, so an event costs one branch when off.
use crate::msg::Origin;
use core::fmt;

/// How much detail an event carries: `Info` for the decisions a reader always wants, `Debug`
/// for the steps of one decision, `Trace` for inner loops and every query computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Info,
    Debug,
    Trace,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Info, Level::Debug, Level::Trace];

    pub fn name(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Debug => "debug",
            Level::Trace => "trace",
        }
    }

    pub fn named(n: &str) -> Option<Level> {
        Self::ALL.into_iter().find(|l| l.name() == n)
    }
}

macro_rules! topics {
    ($($v:ident = $n:literal, $doc:literal;)*) => {
        /// The part of the compiler or its tools an event is about; `--log NAME` selects it.
        /// A new topic is a new variant here, never a string, so filters and help stay complete.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Topic {
            $(#[doc = $doc] $v,)*
        }

        impl Topic {
            pub const ALL: &'static [Topic] = &[$(Topic::$v),*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Topic::$v => $n,)*
                }
            }

            /// What the topic covers, as `--log help` prints it.
            pub fn about(self) -> &'static str {
                match self {
                    $(Topic::$v => $doc,)*
                }
            }

            pub fn named(n: &str) -> Option<Topic> {
                Self::ALL.iter().copied().find(|t| t.name() == n)
            }
        }
    };
}

topics! {
    Query = "query", "each query computed, keyed by its key (a memo hit says nothing)";
    Parse = "parse", "parsing and syntax recovery";
    Decls = "decls", "declarations, names and imports";
    Unify = "unify", "type unification and inference";
    Impls = "impls", "impl and trait search";
    Check = "check", "type checking of bodies";
    Own = "own", "ownership: lends born and dead, moves, conflicts";
    Lower = "lower", "lowering, with the copies, moves and drops it inserts";
    Link = "link", "the instances link makes";
    Opt = "opt", "optimization passes";
    Emit = "emit", "C++ emission";
    Run = "run", "interpreter and engine runs";
    Diag = "diag", "diagnostics, with the compiler line that made each";
}

/// A field's value. Text built for an event (`format!`) is `Text`.
#[derive(Clone, Debug, PartialEq)]
pub enum Val<'a> {
    Int(i64),
    Bool(bool),
    Str(&'a str),
    Text(String),
}

impl fmt::Display for Val<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Val::Int(n) => write!(f, "{n}"),
            Val::Bool(b) => write!(f, "{b}"),
            Val::Str(s) => f.write_str(s),
            Val::Text(s) => f.write_str(s),
        }
    }
}

macro_rules! ints {
    ($($t:ty),*) => {$(
        impl From<$t> for Val<'_> {
            fn from(n: $t) -> Self {
                Val::Int(i64::try_from(n).unwrap_or(i64::MAX))
            }
        }
    )*};
}
ints!(i64, i32, u32, u64, usize);

impl From<bool> for Val<'_> {
    fn from(b: bool) -> Self {
        Val::Bool(b)
    }
}

impl<'a> From<&'a str> for Val<'a> {
    fn from(s: &'a str) -> Self {
        Val::Str(s)
    }
}

impl<'a> From<&'a String> for Val<'a> {
    fn from(s: &'a String) -> Self {
        Val::Str(s)
    }
}

impl From<String> for Val<'_> {
    fn from(s: String) -> Self {
        Val::Text(s)
    }
}

/// One event, as a sink receives it.
pub struct Event<'a> {
    pub topic: Topic,
    pub level: Level,
    /// The item (fn, type, query key) the event is about, which `@ITEM` filters on.
    pub item: Option<&'a str>,
    pub what: &'a str,
    pub fields: &'a [(&'static str, Val<'a>)],
    /// The compiler line that emitted it.
    pub origin: Origin,
}

/// Where events go; the driver implements it. A database shared by threads holds a
/// `Sink + Send + Sync`.
pub trait Sink {
    /// Whether the sink wants events of `topic` at `level` about `item`. Asked before an
    /// event's fields are built, so it must be cheap.
    fn on(&self, topic: Topic, level: Level, item: Option<&str>) -> bool;

    /// Whether any event of `topic` at `level` can be wanted, whatever its item: asked before
    /// an item's name is built.
    fn wants(&self, topic: Topic, level: Level) -> bool {
        self.on(topic, level, None)
    }

    fn emit(&self, event: &Event<'_>);

    /// A scope opens (`true`) or closes around the events between; text output indents by it.
    fn scope(&self, _open: bool) {}
}

/// What a stage emits through; copy it freely. [`Log::OFF`] wants nothing.
#[derive(Clone, Copy, Default)]
pub struct Log<'a> {
    sink: Option<&'a dyn Sink>,
    item: Option<&'a str>,
}

impl<'a> Log<'a> {
    pub const OFF: Log<'static> = Log {
        sink: None,
        item: None,
    };

    pub fn to(sink: &'a dyn Sink) -> Log<'a> {
        Log {
            sink: Some(sink),
            item: None,
        }
    }

    /// This log, with its events about `item`.
    pub fn at<'b>(self, item: &'b str) -> Log<'b>
    where
        'a: 'b,
    {
        Log {
            sink: self.sink,
            item: Some(item),
        }
    }

    /// Whether events of `topic` at `level` about this log's item are wanted.
    pub fn on(&self, topic: Topic, level: Level) -> bool {
        self.sink.is_some_and(|s| s.on(topic, level, self.item))
    }

    /// Whether any event of `topic` at `level` can be wanted: check it before building an
    /// item name that costs something.
    pub fn wants(&self, topic: Topic, level: Level) -> bool {
        self.sink.is_some_and(|s| s.wants(topic, level))
    }

    /// Emits the event if wanted: a direct call obeys the filter too. [`ev!`](crate::ev) asks
    /// [`Log::on`] first as well, so it builds no fields for an unwanted event.
    #[track_caller]
    pub fn emit(&self, topic: Topic, level: Level, what: &str, fields: &[(&'static str, Val<'_>)]) {
        if let Some(s) = self.sink.filter(|s| s.on(topic, level, self.item)) {
            s.emit(&Event {
                topic,
                level,
                item: self.item,
                what,
                fields,
                origin: Origin::here(),
            });
        }
    }

    /// Opens a scope around the events until the guard drops.
    pub fn open(&self) -> Scope<'a> {
        if let Some(s) = self.sink {
            s.scope(true);
        }
        Scope(self.sink)
    }
}

/// An open scope; dropping it closes the scope.
#[must_use]
pub struct Scope<'a>(Option<&'a dyn Sink>);

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        if let Some(s) = self.0 {
            s.scope(false);
        }
    }
}

/// Emits an event when the log wants it: `ev!(log, Own, Debug, "lend born", var = x)`. The topic
/// and level name [`Topic`] and [`Level`] variants; each field is `name = value` for any value
/// with a [`Val`] `From`, evaluated only when the event is wanted.
#[macro_export]
macro_rules! ev {
    ($log:expr, $topic:ident, $level:ident, $what:expr $(, $k:ident = $v:expr)* $(,)?) => {{
        let log = &$log;
        let (topic, level) = ($crate::log::Topic::$topic, $crate::log::Level::$level);
        if log.on(topic, level) {
            log.emit(topic, level, $what, &[$((stringify!($k), $crate::log::Val::from($v))),*]);
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Keeps the events of one topic up to one level, about one item or any.
    struct Kept {
        want: (Topic, Level, Option<&'static str>),
        seen: RefCell<Vec<String>>,
        depth: Cell<usize>,
    }

    fn kept(t: Topic, l: Level, item: Option<&'static str>) -> Kept {
        Kept {
            want: (t, l, item),
            seen: RefCell::default(),
            depth: Cell::new(0),
        }
    }

    impl Sink for Kept {
        fn on(&self, t: Topic, l: Level, item: Option<&str>) -> bool {
            let (wt, wl, wi) = self.want;
            wt == t && l <= wl && (wi.is_none() || wi == item)
        }

        fn emit(&self, e: &Event<'_>) {
            let fields: Vec<String> = (e.fields.iter())
                .map(|(k, v)| format!(" {k}={v}"))
                .collect();
            self.seen.borrow_mut().push(format!(
                "{}{} {}: {}{} @{}",
                "  ".repeat(self.depth.get()),
                e.topic.name(),
                e.item.unwrap_or("-"),
                e.what,
                fields.concat(),
                e.origin.0.line()
            ));
        }

        fn scope(&self, open: bool) {
            let d = self.depth.get();
            self.depth.set(if open { d + 1 } else { d - 1 });
        }
    }

    fn lines(k: &Kept) -> Vec<String> {
        let at = |s: &String| {
            s.rsplit_once(" @")
                .map_or(s.clone(), |(l, _)| l.to_string())
        };
        k.seen.borrow().iter().map(at).collect()
    }

    #[test]
    fn an_unwanted_event_builds_no_fields() {
        let built = Cell::new(0);
        let f = || {
            built.set(built.get() + 1);
            1i64
        };
        ev!(Log::OFF, Own, Debug, "lend born", n = f());
        let k = kept(Topic::Unify, Level::Trace, None);
        ev!(Log::to(&k), Own, Debug, "lend born", n = f());
        assert_eq!(built.get(), 0);
        assert!(k.seen.borrow().is_empty());
    }

    #[test]
    fn a_direct_emit_obeys_the_filter() {
        let k = kept(Topic::Own, Level::Debug, Some("main"));
        Log::to(&k)
            .at("main")
            .emit(Topic::Own, Level::Trace, "too fine", &[]);
        Log::to(&k)
            .at("other")
            .emit(Topic::Own, Level::Debug, "other item", &[]);
        Log::to(&k).emit(Topic::Unify, Level::Debug, "other topic", &[]);
        assert!(k.seen.borrow().is_empty());
        Log::to(&k)
            .at("main")
            .emit(Topic::Own, Level::Debug, "kept", &[]);
        assert_eq!(lines(&k), ["own main: kept"]);
    }

    #[test]
    fn a_wanted_event_carries_its_item_fields_and_the_emitting_line() {
        let k = kept(Topic::Own, Level::Debug, Some("main"));
        let log = Log::to(&k);
        let line = line!() + 1;
        ev!(
            log.at("main"),
            Own,
            Debug,
            "lend born",
            var = "x",
            srcs = 2usize
        );
        ev!(log.at("other"), Own, Debug, "lend born");
        ev!(log.at("main"), Own, Trace, "too fine");
        ev!(log.at("main"), Unify, Info, "other topic");
        let want = format!("own main: lend born var=x srcs=2 @{line}");
        assert_eq!(*k.seen.borrow(), [want]);
    }

    #[test]
    fn scopes_nest_and_close_when_dropped() {
        let k = kept(Topic::Query, Level::Trace, None);
        let log = Log::to(&k);
        {
            let _s = log.open();
            ev!(log, Query, Trace, "inner");
        }
        ev!(log, Query, Trace, "outer");
        assert_eq!(lines(&k), ["  query -: inner", "query -: outer"]);
    }

    #[test]
    fn every_topic_and_level_is_found_by_its_name() {
        for &t in Topic::ALL {
            assert_eq!(Topic::named(t.name()), Some(t));
            assert!(!t.about().is_empty());
        }
        for l in Level::ALL {
            assert_eq!(Level::named(l.name()), Some(l));
        }
        assert_eq!(Topic::named("nope"), None);
    }
}
