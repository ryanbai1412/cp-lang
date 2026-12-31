//! Interpreter runs as contract 7's sessions. The interpreter walks the IR on the host stack,
//! so a run stops between two steps by leaving the walk, and goes on, or goes back to a
//! checkpoint, by replaying from the start: a run is a function of its input, and of the calls
//! the session made at the points it made them, which the session keeps (`plan`).
use crate::value::Edge;
use crate::value::NOT_DATA;
use crate::{Machine, R, V};
use cpl_ir::ir::Func;
use cpl_ir::layout::Layouts;
use cpl_ir::ops::{self, Fault, InputMark};
use cpl_ir::prog::{CTy, Program};
use cpl_ir::run::{Calls, Limits, Outcome, Room, RunInput, Trap, Value, Written, WrittenMark};
use cpl_ir::session::{data, Backend, Called, Cancel, Checkpoint, Foreign, Prepared, Ran, Session};

/// A program the reference interpreter runs: it starts any number of runs (contract 7's
/// `Backend`).
pub struct Interp<'p> {
    p: &'p Program,
    funcs: &'p [Func<CTy>],
    prepared: Prepared,
}

impl<'p> Interp<'p> {
    pub fn new(p: &'p Program, funcs: &'p [Func<CTy>]) -> Interp<'p> {
        Interp {
            p,
            funcs,
            prepared: Prepared::fresh(),
        }
    }
}

impl Backend for Interp<'_> {
    fn start(&self, mut input: RunInput) -> Box<dyn Session + '_> {
        let out = Written::to(input.out.take());
        let io = std::mem::replace(&mut input.io, cpl_ir::run::Io::Fixed(Vec::new()));
        let input_now = io.input();
        Box::new(Run {
            p: self.p,
            prepared: self.prepared,
            funcs: self.funcs,
            limits: input.limits,
            calls: Calls::new(input.log.take(), self.funcs),
            begun: (out.saved(), input_now.saved()),
            out,
            input: input_now,
            taken: 0,
            state: State::Live,
            plan: Vec::new(),
            lays: Layouts::default(),
            cancel: Cancel::default(),
        })
    }
}

/// Where in a run a session made a call.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Point {
    /// After this many steps (0: before `main`).
    Steps(u64),
    /// After `main` ended.
    End,
}

/// A call the session made, and the inner step a cancel stopped it after, if one did.
#[derive(Clone)]
struct Logged {
    at: Point,
    f: usize,
    args: Vec<Value>,
    cut: Option<u64>,
}

#[derive(Clone)]
enum State {
    Live,
    Ended(Option<Trap>),
    /// Past `Limits::oracle_depth`: no run to compare.
    TooDeep(Trap),
}

/// How a walk stopped between two steps.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Halt {
    Paused,
    Cancelled,
    /// A cancel stopped the call the session made.
    Cut,
}

/// A call the walk makes for the session where it was made, its arguments read.
pub(crate) struct Planned {
    at: Point,
    f: usize,
    args: Vec<V>,
    cut: Option<u64>,
}

/// What a walk owes the session: the steps it counts, where it stops, and the session's calls
/// it makes on the way.
pub(crate) struct Steps<'a> {
    taken: u64,
    /// It stops after this many steps.
    stop: u64,
    /// The steps before this many replay the session's own: no cancel stops them and the
    /// log saw them.
    from: u64,
    plan: &'a [Planned],
    next: usize,
    /// Whether the last call in `plan` is new: the one a cancel may stop.
    fresh: bool,
    /// The session's calls running, and the steps the innermost has taken.
    hosted: usize,
    inner: u64,
    /// Whether the call running is the fresh one.
    in_fresh: bool,
    cancel: Cancel,
    pub(crate) halt: Option<Halt>,
    /// How the last call made ended.
    last: Option<Result<V, Halt>>,
}

/// A trap no run reports: the walk leaves this way when it stops between two steps.
fn halted<T>() -> R<T> {
    Err(Fault::Internal("a run stopped between two steps").into())
}

impl<'a> Machine<'a> {
    /// A step taken: the session's calls made at this point, and a stop if the run stops here.
    pub(crate) fn tick(&mut self) -> R<()> {
        let s = &mut self.steps;
        if s.hosted > 0 {
            s.inner += 1;
            let cut = s.plan.get(s.next.wrapping_sub(1)).and_then(|c| c.cut);
            if cut == Some(s.inner) || (s.in_fresh && s.cancel.take()) {
                s.halt = Some(Halt::Cut);
                return halted();
            }
            return Ok(());
        }
        s.taken += 1;
        let at = s.taken;
        self.planned(Point::Steps(at))?;
        let s = &mut self.steps;
        if s.taken == s.stop {
            s.halt = Some(Halt::Paused);
            return halted();
        }
        if s.taken >= s.from && s.cancel.take() {
            s.halt = Some(Halt::Cancelled);
            return halted();
        }
        Ok(())
    }
    /// Whether what runs now runs for the first time, which the run log sees.
    pub(crate) fn live(&self) -> bool {
        let s = &self.steps;
        if s.hosted == 0 {
            s.taken >= s.from
        } else {
            s.in_fresh
        }
    }
    /// The session's calls made at `at`, each where the walk is, on the globals as they are.
    fn planned(&mut self, at: Point) -> R<()> {
        let plan = self.steps.plan;
        while let Some(c) = plan.get(self.steps.next).filter(|c| c.at == at) {
            self.steps.next += 1;
            let (frames, cur, origin) = (self.frames.len(), self.cur, self.at);
            self.steps.in_fresh = self.steps.fresh && self.steps.next == plan.len();
            (self.steps.hosted, self.steps.inner) = (self.steps.hosted + 1, 0);
            let ran = self.call(c.f, c.args.clone(), None);
            self.steps.hosted -= 1;
            self.steps.last = Some(match ran {
                Ok((v, _, _)) => Ok(v),
                Err(_) if self.steps.halt == Some(Halt::Cut) && !self.too_deep => {
                    self.steps.halt = None;
                    self.frames.truncate(frames);
                    (self.cur, self.at) = (cur, origin);
                    Err(Halt::Cut)
                }
                Err(t) => return Err(t),
            });
        }
        Ok(())
    }
    /// The whole run the session drives: its calls before `main`, `main`, its calls after.
    fn host(&mut self) -> R<()> {
        self.planned(Point::Steps(0))?;
        if self.steps.stop == 0 {
            self.steps.halt = Some(Halt::Paused);
            return halted();
        }
        self.call(self.p.main, Vec::new(), None)?;
        self.planned(Point::End)
    }
}

/// One interpreter run.
pub(crate) struct Run<'p> {
    p: &'p Program,
    prepared: Prepared,
    funcs: &'p [Func<CTy>],
    limits: Limits,
    calls: Calls,
    out: Written,
    input: ops::Input,
    /// Where output and input were before anything ran: where each replay starts.
    begun: (WrittenMark, InputMark),
    taken: u64,
    state: State,
    plan: Vec<Logged>,
    lays: Layouts,
    cancel: Cancel,
}

/// How a replay stopped.
enum Reached {
    Ended(Option<Trap>),
    Stopped(Halt),
    TooDeep(Trap),
}

impl Run<'_> {
    /// Replays the run from its start, the session's calls made where they were, and stops
    /// after `stop` steps; the steps before `from` were run before. Whether the fresh last
    /// call ended, and how.
    fn replay(&mut self, stop: u64, from: u64, fresh: bool) -> (Reached, Option<Result<V, Halt>>) {
        self.out.replay(&self.begun.0);
        self.input.back_to(self.begun.1);
        let mut edge = Edge {
            p: self.p,
            lays: &mut self.lays,
        };
        let plan: Vec<Planned> = (self.plan.iter())
            .map(|c| Planned {
                at: c.at,
                f: c.f,
                args: (c.args.iter().zip(&self.funcs[c.f].params))
                    .map(|(a, (l, _))| edge.taken_in(&self.funcs[c.f].locals[*l], a))
                    .collect::<Result<_, _>>()
                    .unwrap_or_default(),
                cut: c.cut,
            })
            .collect();
        let mut m = Machine {
            p: self.p,
            funcs: self.funcs,
            globals: vec![V::Unit; self.p.globals.len()],
            frames: Vec::new(),
            out: std::mem::take(&mut self.out),
            input: std::mem::replace(&mut self.input, ops::Input::new(&[])),
            rand: ops::RAND_SEED,
            at: 0,
            cur: 0,
            room: Room::new(self.p, self.limits),
            deep: self.limits.oracle_depth(),
            too_deep: false,
            spare: Vec::new(),
            calls: std::mem::replace(&mut self.calls, Calls::OFF),
            steps: Steps {
                taken: 0,
                stop,
                from,
                plan: &plan,
                next: 0,
                fresh,
                hosted: 0,
                inner: 0,
                in_fresh: false,
                cancel: self.cancel.clone(),
                halt: None,
                last: None,
            },
        };
        let ran = m.host();
        let trap = |t: Trap| Trap {
            origin: m.at,
            calls: m.calls(),
            ..t
        };
        let reached = match (ran, m.steps.halt) {
            (Err(t), _) if m.too_deep => Reached::TooDeep(trap(*t.0)),
            (_, Some(h)) => Reached::Stopped(h),
            (Ok(()), None) => Reached::Ended(None),
            (Err(t), None) => Reached::Ended(Some(trap(*t.0))),
        };
        if let (true, Some(Err(Halt::Cut)), Some(c)) = (fresh, &m.steps.last, self.plan.last_mut())
        {
            c.cut = Some(m.steps.inner);
        }
        let last = m
            .steps
            .last
            .take()
            .filter(|_| fresh && m.steps.next == plan.len());
        self.taken = m.steps.taken;
        (self.out, self.input, self.calls) = (m.out, m.input, m.calls);
        (reached, last)
    }
    /// The session where a replay stopped.
    fn reach(&mut self, r: Reached) -> Ran {
        match r {
            Reached::Ended(trap) => {
                self.state = State::Ended(trap);
                Ran::Ended
            }
            Reached::Stopped(Halt::Cancelled) => Ran::Cancelled,
            Reached::Stopped(_) => Ran::Paused,
            Reached::TooDeep(t) => {
                self.state = State::TooDeep(t);
                Ran::TooDeep
            }
        }
    }
    /// Replays to where the session is, as it was: nothing runs for the first time.
    fn rebuild(&mut self) {
        let stop = match self.state {
            State::Live => self.taken,
            State::Ended(_) | State::TooDeep(_) => u64::MAX,
        };
        let (reached, _) = self.replay(stop, u64::MAX, false);
        if let State::Live = self.state {
            self.reach(reached);
        }
    }
}

impl Session for Run<'_> {
    fn step(&mut self, steps: u64) -> Ran {
        match self.state {
            State::Live => {}
            State::Ended(_) => return Ran::Ended,
            State::TooDeep(_) => return Ran::TooDeep,
        }
        if steps == 0 {
            return Ran::Paused;
        }
        let (reached, _) = self.replay(self.taken.saturating_add(steps), self.taken, false);
        self.reach(reached)
    }
    fn steps(&self) -> u64 {
        self.taken
    }
    fn snapshot(&self) -> Checkpoint {
        let saved = Saved {
            taken: self.taken,
            state: self.state.clone(),
            plan: self.plan.clone(),
        };
        Checkpoint::new(self.prepared, saved)
    }
    fn restore(&mut self, c: &Checkpoint) -> Result<(), Foreign> {
        let s: &Saved = c.of(self.prepared)?;
        (self.taken, self.state) = (s.taken, s.state.clone());
        self.plan.clone_from(&s.plan);
        let sent = self.out.saved();
        self.rebuild();
        // The output past the checkpoint is taken back: the sink gets it again if it is
        // written again.
        let now = self.out.saved();
        self.out.replay(&sent);
        self.out.back_to(&now);
        Ok(())
    }
    fn cancel(&self) -> Cancel {
        self.cancel.clone()
    }
    fn call(&mut self, f: usize, args: &[Value]) -> Result<Value, Called> {
        let at = match self.state {
            State::Live => Point::Steps(self.taken),
            State::Ended(None) => Point::End,
            State::Ended(Some(_)) => return Err(Called::Refused("the run ended in a trap")),
            State::TooDeep(_) => return Err(Called::TooDeep),
        };
        let func = self
            .funcs
            .get(f)
            .ok_or(Called::Refused("no fn of the program"))?;
        if args.len() != func.params.len() {
            return Err(Called::Refused(
                "arguments of another number than the fn's params",
            ));
        }
        let mut edge = Edge {
            p: self.p,
            lays: &mut self.lays,
        };
        for (a, (l, _)) in args.iter().zip(&func.params) {
            edge.taken_in(&func.locals[*l], a)
                .map_err(Called::Refused)?;
        }
        if !data(self.p.rep(&func.ret)) {
            return Err(Called::Refused(NOT_DATA));
        }
        self.plan.push(Logged {
            at,
            f,
            args: args.to_vec(),
            cut: None,
        });
        let (stop, from) = match at {
            Point::Steps(k) => (k, k),
            Point::End => (u64::MAX, u64::MAX),
        };
        let (reached, last) = self.replay(stop, from, true);
        let ran = self.reach(reached);
        match (last, ran) {
            (Some(Ok(v)), _) => {
                let mut edge = Edge {
                    p: self.p,
                    lays: &mut self.lays,
                };
                edge.out_of(&func.ret, &v).map_err(Called::Refused)
            }
            (Some(Err(_)), _) => Err(Called::Cancelled),
            (None, Ran::TooDeep) => Err(Called::TooDeep),
            (None, _) => match &self.state {
                State::Ended(Some(t)) => Err(Called::Trap(t.clone())),
                State::Live | State::Ended(None) | State::TooDeep(_) => {
                    Err(Called::Refused("the call was not made"))
                }
            },
        }
    }
    fn outcome(self: Box<Self>) -> Outcome {
        let trap = match self.state {
            State::Live => None,
            State::Ended(trap) => trap,
            State::TooDeep(t) => Some(t),
        };
        self.out.end(trap)
    }
}

/// An interpreter run's state: the steps it has run and the calls the session made, which a
/// replay makes it again from.
struct Saved {
    taken: u64,
    state: State,
    plan: Vec<Logged>,
}

impl<'a> Machine<'a> {
    /// After a region body went on: a lent item (`yields lends`) read whole from a local
    /// takes back what the body left in the loop variable (R06.3.4).
    pub(super) fn handed_back(
        &mut self,
        fp: usize,
        r: super::Region<'a>,
        e: &cpl_ir::ir::Expr<CTy>,
    ) {
        use cpl_ir::ir::{Hands, Place, EK};
        let funcs: &'a [Func<CTy>] = self.funcs;
        let f = &funcs[self.frames[fp].f];
        if let (Some((Hands::Lent, _)), EK::Copy(Place::Local(l))) = (&f.region, &e.kind) {
            self.frames[fp].locals[*l] = std::mem::take(&mut self.frames[r.fp].locals[r.var]);
        }
    }
}
