//! What a run of a program comes to, the same for every engine: its output, its events and
//! how it stopped (contract 7).
use crate::build::Judge;
use crate::ids::SourceId;
use crate::ir::{EventKind, Func, FuncKey, IrStage, Site};
use crate::layout::Layouts;
use crate::ops::{self, Fault, Input};
use crate::prog::{CTy, Program};
use cpl_base::log::{Level, Log, Sink, Topic};
use std::collections::BTreeMap;
use std::sync::Arc;

mod calls;
pub use calls::CallOrder;
use calls::{chain, recursion};

#[derive(Clone, Debug)]
pub struct Trap {
    pub fault: Fault,
    /// The innermost site of the user's file or a library's that was running: its
    /// `Program::origins` number, 0 for none.
    pub origin: u32,
    pub msg: String,
    /// The calls it left, innermost first: each fn and the origin running in it. Only the
    /// reference interpreter and the engine fill it: generated C++ keeps no frames (decisions.md).
    pub calls: Vec<(usize, u32)>,
}
impl Trap {
    /// The trap's code in the diagnostic registry, or `ops::INTERNAL`.
    pub fn code(&self) -> &'static str {
        self.fault.code()
    }
}
/// What a run is given (contract 0's `RunInput`): its input, its limits, and where its output
/// goes as it is written.
pub struct RunInput {
    pub io: Io,
    pub limits: Limits,
    /// Where the output goes at each flush, at each read that must wait for more input, and at
    /// exit (R10.4); `None` keeps it all for `Outcome::output`.
    pub out: Option<Box<dyn std::io::Write + Send>>,
    /// Where the run reports each fn call (`--log run=trace@F`); `None` reports nothing.
    pub log: Option<RunLog>,
}
/// Where a run reports what it does, and the label it reports each fn by.
#[derive(Clone)]
pub struct RunLog {
    pub sink: Arc<dyn Sink + Send + Sync>,
    /// Each fn's label by its index, as `dump` names it (`push<Int>`); a fn without one is
    /// reported by its `Func::name`.
    pub labels: Arc<[String]>,
}

impl RunLog {
    /// Reports to `sink`, each fn by its `Func::name`.
    pub fn to(sink: Arc<dyn Sink + Send + Sync>) -> RunLog {
        RunLog {
            sink,
            labels: Arc::from([]),
        }
    }
}

/// The fn calls a run reports, the same in every backend (signals.md, automatic tracing): each
/// call of a fn the log wants is a `run.call` event and a scope the calls it makes nest in. Which
/// fns the log wants is decided once, so a run nobody watches pays one bounds check per call.
pub struct Calls {
    sink: Option<Arc<dyn Sink + Send + Sync>>,
    names: Vec<String>,
    on: Vec<bool>,
}

impl Calls {
    pub const OFF: Calls = Calls {
        sink: None,
        names: Vec::new(),
        on: Vec::new(),
    };

    /// The calls of `funcs`, by index, that `log` wants.
    pub fn new<T: IrStage>(log: Option<RunLog>, funcs: &[Func<T>]) -> Calls {
        let Some(RunLog { sink, labels }) = log else {
            return Calls::OFF;
        };
        let names: Vec<String> = (funcs.iter().enumerate())
            .map(|(i, f)| labels.get(i).unwrap_or(&f.name).clone())
            .collect();
        let wants = |n: &String| Log::to(&*sink).at(n).on(Topic::Run, Level::Trace);
        let on: Vec<bool> = names.iter().map(wants).collect();
        if !on.contains(&true) {
            return Calls::OFF;
        }
        Calls {
            sink: Some(sink),
            names,
            on,
        }
    }

    /// Fn `f` is called with `depth` calls running.
    pub fn enter(&self, f: usize, depth: usize) {
        let (Some(true), Some(s)) = (self.on.get(f), self.sink.as_deref()) else {
            return;
        };
        let log = Log::to(s).at(&self.names[f]);
        cpl_base::ev!(log, Run, Trace, "call", depth = depth);
        s.scope(true);
    }

    /// Fn `f`'s call ends.
    pub fn leave(&self, f: usize) {
        if let (Some(true), Some(s)) = (self.on.get(f), self.sink.as_deref()) {
            s.scope(false);
        }
    }
}
/// Where a run's input comes from (contract 0).
pub enum Io {
    /// All of it, given before the run.
    Fixed(Vec<u8>),
    /// Read as the program reads: a terminal or a pipe.
    Stream(Box<dyn std::io::Read + Send>),
    /// An `@interactor`'s: the hidden test, given before the run, and the solution's output,
    /// read as it comes, which a swap trades it for (R06.4.3).
    Judged(Vec<u8>, Box<dyn std::io::Read + Send>),
}
impl Io {
    /// The program's input, read as it asks.
    pub fn input(self) -> Input {
        match self {
            Io::Fixed(b) => Input::new(&b),
            Io::Stream(r) => Input::streamed(r),
            Io::Judged(test, sol) => Input::new(&test).with_peer(Input::streamed(sol)),
        }
    }
}
/// The stack a run's calls take against `Limits::stack`, by one rule on every backend: a call
/// takes its raw instance's frame words (`Layouts::frame_words`), whichever form runs, and
/// two more, the return address and frame link a native call keeps. Only a call of a fn that
/// can recur, or calls one that can, is checked (`Stack::checked`); the calls a checked call
/// makes to the others end before it does, so its check takes the words of their deepest
/// chain too (`Stack::chain`), and they enter unchecked.
#[derive(Clone, Default)]
pub struct Stack {
    /// `Limits::stack_words`.
    room: u64,
    /// The globals' words, below every frame.
    base: u64,
    /// What a checked call's check takes: its words and its unchecked calls' deepest chain.
    cost: Vec<u64>,
    /// What a checked call keeps while it runs: its own words.
    keep: Vec<u64>,
    checked: Vec<bool>,
    /// The words taken up to and including each checked call running, outermost first, by
    /// the number of calls running below it.
    at: Vec<(usize, u64)>,
}
impl Stack {
    pub fn new(p: &Program, limits: Limits) -> Stack {
        let mut lays = Layouts::default();
        let words: Vec<u64> = (p.insts.iter()).map(|f| lays.call_words(p, f)).collect();
        let base = lays.globals_words(p);
        let (callees, checked) = recursion(p);
        let mut deepest = vec![None; words.len()];
        let cost = (0..words.len())
            .map(|f| {
                let below = chain(f, &callees, &checked, &words, &mut deepest);
                if checked[f] {
                    words[f] + below
                } else {
                    0
                }
            })
            .collect();
        let keep = (0..words.len())
            .map(|f| if checked[f] { words[f] } else { 0 })
            .collect();
        Stack {
            room: limits.stack_words(),
            base,
            cost,
            keep,
            checked,
            at: Vec::new(),
        }
    }
    /// Whether a call of fn `f` is checked: it can recur. One that cannot enters unchecked,
    /// its words taken by the check of the checked call it runs under.
    pub fn checked(&self, f: usize) -> bool {
        self.checked.get(f).copied().unwrap_or(true)
    }
    /// The words a call of fn `f` keeps while it runs, as `enter` charges it: none for an
    /// unchecked call, whose words its checked caller's check took.
    pub fn words(&self, f: usize) -> u64 {
        self.keep[f]
    }
    /// The words of the deepest chain of unchecked calls a checked call of `f` makes, which
    /// its check takes beside its own words but which it keeps only while they run.
    pub fn chain(&self, f: usize) -> u64 {
        self.cost[f] - self.keep[f]
    }
    /// The words below the first call.
    pub fn base(&self) -> u64 {
        self.base
    }
    /// This stack, empty, for a run under `limits`.
    pub fn with(&self, limits: Limits) -> Stack {
        Stack {
            room: limits.stack_words(),
            ..self.clone()
        }
    }
    /// Enters a call of `f` beside `calls` calls running, unless the stack runs out. The calls
    /// past `calls` have returned, so no backend says when a call leaves.
    pub fn enter(&mut self, f: usize, calls: usize) -> Result<(), Fault> {
        self.enter_past(f, 0, calls)
    }
    /// `enter`, from inside calls a backend runs in its caller's frame, which take `inlined`
    /// words above the innermost call running: an inlined call takes what a call takes.
    pub fn enter_past(&mut self, f: usize, inlined: u64, calls: usize) -> Result<(), Fault> {
        if !self.checked(f) {
            return Ok(());
        }
        while self.at.last().is_some_and(|&(c, _)| c >= calls) {
            self.at.pop();
        }
        let at = self.at.last().map_or(self.base, |&(_, w)| w);
        ops::stack_enter(at + inlined, self.cost[f], self.room)?;
        self.at.push((calls, at + inlined + self.keep[f]));
        Ok(())
    }
    /// Whether calls run in the frame of the innermost of `calls` calls, `inlined` words in
    /// all, fit: the check `enter` makes for each of them.
    pub fn fits(&self, inlined: u64, calls: usize) -> Result<(), Fault> {
        let at = (self.at.iter().rev())
            .find(|&&(c, _)| c < calls)
            .map_or(self.base, |&(_, w)| w);
        ops::stack_enter(at, inlined, self.room).map(drop)
    }
}
/// What a run takes against its `Limits`: the stack of its calls, and each storage it makes
/// against `Limits::memory`.
pub struct Room {
    pub stack: Stack,
    memory: i64,
    lays: Layouts,
}
impl Room {
    pub fn new(p: &Program, limits: Limits) -> Room {
        Room {
            stack: Stack::new(p, limits),
            memory: i64::try_from(limits.memory).unwrap_or(i64::MAX),
            lays: Layouts::default(),
        }
    }
    /// The cells of a new storage of type `t`, `n` of them asked for (`ops::storage_size`).
    pub fn cells(&mut self, p: &Program, t: &CTy, n: i64) -> Result<usize, Fault> {
        let CTy::Raw(elem) = t else {
            return Err(Fault::Internal("storage of a type that is not storage"));
        };
        let l = self.lays.of(p, elem);
        crate::ops::storage_size(n, self.lays.cell_bytes(l), self.memory)
    }
}
/// A value handed to a run from outside it, as `Entry::Call`'s arguments (contract 7): the words
/// `Layouts` lays its type out in, and the storages they hold. A handle word `h` names
/// `storages[h - 1]`; 0 names none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub words: Vec<u64>,
    pub storages: Vec<Storage>,
}
/// One storage a `Value` holds: `len` cells, each the words its element type lays out in. A
/// cell's handle words index the `Value`'s `storages` too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Storage {
    pub len: u64,
    pub cells: Vec<u64>,
}

/// The most host bytes a C++ frame of a fn on a call cycle takes per byte
/// `Layouts::call_words` charges it, g++ -O2: 4.36 measured over the corpus, with a
/// third again for code not in it (decision 715; the run_stack test holds it).
pub const HOST_PER_COUNTED: u64 = 6;
/// The same under -fsanitize=address,undefined: 44.6 measured, on the run_stack test's
/// recursion that prints (30.4 over the corpus), with the same margin rounded up.
pub const HOST_PER_COUNTED_ASAN: u64 = 64;
/// Host stack past the counted frames: the runtime's own calls under the deepest CP call.
pub const HOST_SLACK: u64 = 1 << 20;
/// Bytes of host stack one call of the reference interpreter takes, at most.
pub const ORACLE_CALL_BYTES: u64 = 1 << 14;
pub const ORACLE_MIN_DEPTH: usize = 128;
/// The exit codes of `cpl-dev` and the C++ it builds (spec/tools/cli.md), one table so a
/// script, stress or the judge reading `cpl run`'s code never mistakes one end for another.
/// 2 is also `HostFailure::Refused`'s; the reference interpreter's test-only 5 is not here.
pub const EXIT_REJECTED: i32 = 1;
pub const EXIT_TRAPPED: i32 = 3;
pub const EXIT_REFUSED: i32 = 4;
pub const EXIT_HOST_OVERFLOW: i32 = 6;
/// The binary was built from other sources or another checkout than the ones it is run on
/// (signals.md 1a, item 7); it ran nothing.
pub const EXIT_STALE: i32 = 7;
/// Whoever read stdout closed it (`| head`), the code a shell gives a process SIGPIPE ended.
pub const EXIT_BROKEN_PIPE: i32 = 141;
/// How a run ends when its host, not the program, fails it, with the exit code and line the
/// engine and the C++ give: a host stack the machine will not give, or one the run outgrew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostFailure {
    Refused,
    Overflow,
}
impl HostFailure {
    pub fn exit(self) -> i32 {
        match self {
            HostFailure::Refused => 2,
            HostFailure::Overflow => EXIT_HOST_OVERFLOW,
        }
    }
    /// Its line on stderr, without the program's name.
    pub fn line(self) -> &'static str {
        match self {
            HostFailure::Refused => "this machine will not give the run its host stack",
            HostFailure::Overflow => "host stack overflow",
        }
    }
}
/// What a run may use (contract 0's `Limits`).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Bytes of stack. A call takes `layout::Layouts::call_words` of it (`ops::stack_enter`).
    pub stack: u64,
    /// Bytes of memory: one storage of `n` cells takes `n` times its cell's
    /// `Layouts::cell_bytes`, and `ops::storage_size` refuses one past this.
    pub memory: u64,
}
impl Limits {
    /// The words of stack a run has.
    pub fn stack_words(&self) -> u64 {
        self.stack / 8
    }
    /// Bytes of host stack the C++ runs `main` on: `HOST_PER_COUNTED` (`HOST_PER_COUNTED_ASAN`
    /// under ASan) bytes a counted byte, so the count runs out first (decision 715).
    pub fn host_stack(&self, asan: bool) -> u64 {
        let per = if asan {
            HOST_PER_COUNTED_ASAN
        } else {
            HOST_PER_COUNTED
        };
        self.stack.saturating_mul(per).saturating_add(HOST_SLACK)
    }
    /// The host stacks the C++ asks for in turn while the machine refuses: `host_stack`, then
    /// half of the last, never below `stack` (decision 715).
    pub fn host_tries(&self, asan: bool) -> Vec<u64> {
        let mut tries = vec![self.host_stack(asan)];
        while let Some(&last) = tries.last().filter(|&&n| n > self.stack) {
            tries.push((last / 2).max(self.stack));
        }
        tries
    }
    /// The reference interpreter's depth cap: `ORACLE_CALL_BYTES` of its host stack a call,
    /// `ORACLE_MIN_DEPTH` calls at least (decision 703).
    pub fn oracle_depth(&self) -> usize {
        usize::try_from(self.stack / ORACLE_CALL_BYTES)
            .map_or(usize::MAX, |d| d.max(ORACLE_MIN_DEPTH))
    }
    /// A run on `judge`: its memory, and a stack as large; with no judge, the generic judge's
    /// 256 MB. The snapshot names the judge (contract 0), so every backend reads it from there.
    pub fn of(judge: Option<&Judge>) -> Limits {
        let bytes = judge.map_or(256, |j| j.memory_mb) << 20;
        Limits {
            stack: bytes,
            memory: bytes,
        }
    }
}
impl Default for Limits {
    fn default() -> Limits {
        Limits::of(None)
    }
}
impl RunInput {
    /// A run of all of `input`, under the default limits.
    pub fn fixed(input: &str) -> RunInput {
        RunInput {
            io: Io::Fixed(input.as_bytes().to_vec()),
            limits: Limits::default(),
            out: None,
            log: None,
        }
    }
}
/// An event a run reported: its point's kind, `func`'s `sites[site]`, and its values shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fired {
    pub kind: EventKind,
    pub func: u32,
    pub site: Site,
    pub vals: Vec<String>,
}

/// What a run writes: its output and its events. While an event shows a value, what is
/// written goes to that value, and the code that shows it places no events (contract 8).
#[derive(Default)]
pub struct Written {
    pub text: String,
    /// What `debug` writes apart from the output (Rtrace.4).
    pub err: String,
    pub events: Vec<Fired>,
    budget: Option<EventBudget>,
    /// Where the text was at each value the next event has not yet taken.
    marks: Vec<usize>,
    /// `RunInput::out`, and how much of the text it has been handed.
    sink: Option<Box<dyn std::io::Write + Send>>,
    sent: usize,
}

/// What a run has written at a session's checkpoint.
#[derive(Clone)]
pub struct WrittenMark {
    text: String,
    events: Vec<Fired>,
    budget: Option<EventBudget>,
    marks: Vec<usize>,
}

/// A prefix of whole events. Once a charge fails, even smaller events are skipped.
#[derive(Clone, Copy)]
struct EventBudget {
    events: usize,
    bytes: usize,
    truncated: bool,
}

impl EventBudget {
    fn charge(&mut self, bytes: usize) -> bool {
        if self.truncated || bytes > self.bytes {
            self.truncated = true;
            return false;
        }
        self.bytes -= bytes;
        true
    }
}

impl Written {
    /// What it holds now, its sink aside.
    pub fn saved(&self) -> WrittenMark {
        WrittenMark {
            text: self.text.clone(),
            events: self.events.clone(),
            budget: self.budget,
            marks: self.marks.clone(),
        }
    }
    /// Holds what `m` saved. The sink keeps what it was handed and is handed what is written
    /// past what it holds again.
    pub fn back_to(&mut self, m: &WrittenMark) {
        self.replay(m);
        self.sent = self.sent.min(self.text.len());
    }
    /// Holds what `m` saved, to be written again as it was: the sink is handed only what goes
    /// past what it was handed.
    pub fn replay(&mut self, m: &WrittenMark) {
        self.text.clone_from(&m.text);
        self.events.clone_from(&m.events);
        self.budget = m.budget;
        self.marks.clone_from(&m.marks);
    }
    /// Output written to `sink` as the run flushes.
    pub fn to(sink: Option<Box<dyn std::io::Write + Send>>) -> Written {
        Written {
            sink,
            ..Written::default()
        }
    }
    /// Hands the sink the text written so far, all but what an event is still taking as a value
    /// (R10.4). A sink that has gone away, a judge that stopped reading, takes nothing more.
    pub fn flush(&mut self) {
        let Some(sink) = &mut self.sink else {
            return;
        };
        let end = self.marks.first().copied().unwrap_or(self.text.len());
        if end <= self.sent {
            return;
        }
        let sent =
            (sink.write_all(&self.text.as_bytes()[self.sent..end])).and_then(|()| sink.flush());
        self.sent = end;
        if sent.is_err() {
            self.sink = None;
        }
    }
    /// How the run ended, with the whole output and its events; the sink gets the rest.
    pub fn end(mut self, trap: Option<Trap>) -> Outcome {
        self.flush();
        Outcome {
            events: self.events,
            output: self.text,
            err: self.err,
            trap,
        }
    }
    /// Whether an event is showing a value now.
    pub fn showing(&self) -> bool {
        !self.marks.is_empty()
    }
    /// Limit the run's event count and payload, including names and value slots.
    pub fn limit_events(&mut self, events: usize, bytes: usize) {
        self.budget = Some(EventBudget {
            events,
            bytes,
            truncated: false,
        });
    }
    pub fn events_truncated(&self) -> bool {
        self.budget.is_some_and(|b| b.truncated)
    }
    /// Reserve the event before running any code to show its values.
    pub fn begin_event(&mut self, bytes: usize) -> bool {
        if self.showing() {
            return false;
        }
        let Some(budget) = &mut self.budget else {
            return true;
        };
        if budget.events == 0 || !budget.charge(bytes) {
            budget.truncated = true;
            return false;
        }
        budget.events -= 1;
        true
    }
    /// Write one character of the pending value, stopping at the byte limit.
    pub fn capture(&mut self, ch: char) -> bool {
        if self
            .budget
            .as_mut()
            .is_some_and(|b| !b.charge(ch.len_utf8()))
        {
            return false;
        }
        self.text.push(ch);
        true
    }
    /// The next value an event shows starts here.
    pub fn mark(&mut self) {
        self.marks.push(self.text.len());
    }
    /// An event with the `n` values written since its marks, which leave the output.
    pub fn fire(&mut self, kind: EventKind, func: u32, site: Site, n: usize) {
        if self.events_truncated() {
            if let Some(&start) = self.marks.first() {
                self.text.truncate(start);
                self.marks.clear();
            }
            return;
        }
        let marks = self.marks.split_off(self.marks.len() - n);
        let ends = marks.iter().skip(1).copied().chain([self.text.len()]);
        let vals = (marks.iter().zip(ends))
            .map(|(&a, b)| String::from(&self.text[a..b]))
            .collect();
        if let Some(&m) = marks.first() {
            self.text.truncate(m);
        }
        self.events.push(Fired {
            kind,
            func,
            site,
            vals,
        });
    }
}

impl Fired {
    /// Its trace line: `ev enter f 3`.
    pub fn line<T: IrStage>(&self, funcs: &[Func<T>]) -> String {
        let mut s = format!("ev {}", self.kind.label(&funcs[self.func as usize].name));
        for v in &self.vals {
            s.push(' ');
            s.push_str(v);
        }
        s
    }
}

/// Where an event is in a run (contract 8): each call it is inside, as the fn and which of
/// its caller's calls it was, its site, and which time that site ran inside this call. Two
/// runs line up by it, not by position in the stream.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct At {
    pub call: Vec<(u32, u32)>,
    pub site: SourceId,
    pub nth: u32,
}

/// Each event's `At`, from the stream alone: an `Enter` opens a call and its `Exit` closes it.
pub fn at<T: IrStage>(events: &[Fired], funcs: &[Func<T>]) -> Vec<At> {
    struct Call {
        path: Vec<(u32, u32)>,
        calls: u32,
        seen: BTreeMap<(u32, Site), u32>,
    }
    let open = |path| Call {
        path,
        calls: 0,
        seen: BTreeMap::new(),
    };
    let mut stack = vec![open(Vec::new())];
    let mut out = Vec::with_capacity(events.len());
    for e in events {
        if e.kind == EventKind::Enter {
            if let Some(caller) = stack.last_mut() {
                let mut path = caller.path.clone();
                path.push((e.func, caller.calls));
                caller.calls += 1;
                stack.push(open(path));
            }
        }
        let Some(call) = stack.last_mut() else {
            continue;
        };
        let nth = call.seen.entry((e.func, e.site)).or_insert(0);
        out.push(At {
            call: call.path.clone(),
            site: funcs[e.func as usize].sites[e.site as usize].clone(),
            nth: *nth,
        });
        *nth += 1;
        if e.kind == EventKind::Exit && stack.len() > 1 {
            stack.pop();
        }
    }
    out
}

pub struct Outcome {
    pub events: Vec<Fired>,
    pub output: String,
    /// What `debug` wrote apart from the output (Rtrace.4).
    pub err: String,
    pub trap: Option<Trap>,
}

impl Trap {
    /// A failed `assert`'s trap, with the message its holes built (R09.3.7).
    pub fn failed(msg: String) -> Trap {
        Trap {
            msg,
            ..Fault::Check(cpl_ty::intr::CheckKind::Assert).into()
        }
    }
    /// Preserve the original operands even when a power overflows in a multiply.
    #[cold]
    pub fn at_int(fault: Fault, op: crate::ir::Intr, a: i64, b: i64) -> Trap {
        use crate::ir::Intr;
        let symbols = [
            (Intr::Add, "+"),
            (Intr::Sub, "-"),
            (Intr::Mul, "*"),
            (Intr::Pow, "**"),
        ];
        let (Fault::Overflow, Some((_, symbol))) =
            (fault, symbols.into_iter().find(|(kind, _)| *kind == op))
        else {
            return fault.into();
        };
        Trap {
            msg: format!("integer overflow: `{a} {symbol} {b}` does not fit in an `Int` (64 bits)"),
            ..fault.into()
        }
    }

    /// A fault reading input token `t`, which a message past its type names.
    pub fn at_token(fault: Fault, t: Option<&str>) -> Trap {
        match (fault, t) {
            // The token stands where the fault's own message says "a whole number in the input".
            (Fault::IntPastInt | Fault::IntPastU64 | Fault::IntPastI128, Some(t)) => Trap {
                msg: (fault.message()).replacen(
                    "a whole number in the input",
                    &format!("`{t}`"),
                    1,
                ),
                ..fault.into()
            },
            _ => fault.into(),
        }
    }
}

impl From<Fault> for Trap {
    fn from(fault: Fault) -> Trap {
        Trap {
            fault,
            origin: 0,
            calls: Vec::new(),
            msg: fault.message().into(),
        }
    }
}

/// A trap's call stack in the user's terms, from every call it left (`calls`: the fn and the
/// origin running in it, innermost first), each origin shown by `line`. Std's fns are left out; past 32 calls, only the 16
/// innermost and the 8 outermost are named.
pub fn call_stack<T: IrStage>(
    funcs: &[Func<T>],
    calls: impl IntoIterator<Item = (usize, u32)>,
    line: impl Fn(u32) -> u32,
) -> Vec<String> {
    let shown: Vec<String> = calls
        .into_iter()
        .filter_map(|(f, o)| {
            let g = funcs.get(f)?;
            (g.written || matches!(g.key, FuncKey::Main))
                .then(|| format!("{} (line {})", g.shown, line(o)))
        })
        .collect();
    let n = shown.len();
    if n <= 32 {
        return shown;
    }
    let mut out = shown[..16].to_vec();
    out.push(format!("... {} frames omitted ...", n - 24));
    out.extend_from_slice(&shown[n - 8..]);
    out
}
