//! Contract 4 and 5: one IR, used generic (`T = Ty`) and per instance (`T = CTy`).
//! After lowering, anything that can trap or has an effect is its own statement:
//! expressions are pure. That fixes evaluation order for every backend.
use crate::ty::*;
pub(crate) use cpl_ty::intr::{CheckKind, FloatFn, Intr, Rounding};
use std::sync::Arc;

mod flow;
mod mode;
mod targets;
mod walk;
pub use flow::Exits;
pub use targets::{visit_calls, visit_targets};
pub use walk::{visit_exprs, visit_types, Walk};

pub use mode::Mode;

#[derive(Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum FuncKey {
    Main,
    /// The code below `@!multitest`: one test case. A `return` in it ends the case.
    Case,
    Decl(FnId),
    /// The `k`-th copy of a `uses` fn, checked under one set of context values (R09.1.4).
    Ctx(FnId, u64),
    /// The `k`-th copy of a fn whose read params' written types a call gave lent parts
    /// (ownership.md 3b.1).
    Lent(FnId, u64),
    Lambda(LambdaId),
    /// A library const's initializer, by its item: link runs it before main, into the const's global.
    Const(crate::ids::ItemNo),
}
impl FuncKey {
    /// The signature query and the linked body name the same parameter layouts.
    pub fn lent_id(id: FnId, shapes: &[Option<Ty>]) -> u64 {
        crate::ids::ItemNo::of_key(0, &(id, shapes)).0
    }

    /// The declared fn it is a copy of.
    pub fn decl(&self) -> Option<FnId> {
        match self {
            FuncKey::Decl(f) | FuncKey::Ctx(f, _) | FuncKey::Lent(f, _) => Some(*f),
            _ => None,
        }
    }
}

/// A node of the user's file that an operation that can trap, a call or a region stands for:
/// an index into its fn's site tables (`Func::sites`, `Func::origins`), so a node is its fn and
/// a local index. Site 0 is code with no place in the user's file (std, derived impls). A trap is reported at the
/// innermost site with a place that is running, so a check std makes fails at the line that
/// called std. Every instance of a generic fn keeps its sites.
pub type Site = u32;

/// A check optimized IR leaves out, and where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proved {
    pub func: usize,
    pub kind: CheckKind,
    pub site: Site,
}

/// What an event point reports (contract 8's `Semantic`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    /// Its fn's body starts; the values are its shown parameters.
    Enter,
    /// Its fn returns; the value is its shown result, if any.
    Exit,
    /// Top-level binding `global` of the user's file was written; the value is what it holds.
    /// `shown` is only what a trace calls it.
    Write { global: u32, shown: Arc<str> },
    /// Local `local` a fn of the user's file names was bound or written; the value is what it
    /// holds, `shown` its name. A trap's note reads the innermost call's (Rtrace.1).
    Bind { local: u32, shown: Arc<str> },
}

impl EventKind {
    /// What a trace line calls it, inside fn `f`.
    pub fn label(&self, f: &str) -> String {
        match self {
            EventKind::Enter => format!("enter {f}"),
            EventKind::Exit => format!("exit {f}"),
            EventKind::Write { shown, .. } | EventKind::Bind { shown, .. } => {
                format!("set {shown}")
            }
        }
    }
}

/// An event point: what it reports, where, and the values it shows. `func` and `site` name
/// the statement it belongs to, `func`'s `sites[site]`, wherever the statement is moved to.
#[derive(Clone, Debug, PartialEq)]
pub struct EventPoint<T: IrStage> {
    pub kind: EventKind,
    pub func: u32,
    pub site: Site,
    pub vals: Vec<Expr<T>>,
}

impl<T: IrStage> EventPoint<T> {
    /// What a trace line calls it.
    pub fn label<U: IrStage>(&self, funcs: &[Func<U>]) -> String {
        self.kind.label(&funcs[self.func as usize].name)
    }
}

/// What a stage's IR names a library const by: generic IR by its item, until link gives each
/// one a global; after link, nothing, so no backend can be handed a const link has not numbered.
pub trait IrStage {
    type Named: Copy + PartialEq + Eq + std::hash::Hash + std::fmt::Debug + Ord;
    /// A `fields` walk checked once (check.md 5.3a): generic IR has it, linked IR does not.
    type Walk: Copy + PartialEq + Eq + std::hash::Hash + std::fmt::Debug + Ord;
    /// A check's choice left to the instance (`EK::Kept`): generic IR has it, linked IR not.
    type Kept: Copy + PartialEq + Eq + std::hash::Hash + std::fmt::Debug + Ord;
}
/// The const a linked place can name: none.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum NoNamed {}
/// A walk in generic IR, which link unrolls once per field.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Walks;
/// The walk linked IR can hold: none, link unrolled each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum NoWalk {}
/// A check generic IR keeps tagged with its name, which each instance keeps or drops.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Kepts;
/// The tagged check linked IR can hold: none, link chose each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum NoKept {}
impl IrStage for Ty {
    type Named = crate::whole::Named;
    type Walk = Walks;
    type Kept = Kepts;
}
impl IrStage for crate::prog::CTy {
    type Named = NoNamed;
    type Walk = NoWalk;
    type Kept = NoKept;
}
use crate::prog::CTy;

#[derive(Clone, Debug, PartialEq)]
pub enum Place<T: IrStage = CTy> {
    Local(usize),
    Global(usize),
    /// A library `const` before link numbers it a global.
    Named(T::Named),
    Field(Box<Place<T>>, usize),
    /// The payload of member `i`: an enum's variant, or in canonical IR a fn-value set's member.
    Variant(Box<Place<T>>, usize),
    /// The variable a captured reference points at.
    Deref(Box<Place<T>>),
    /// Cell `i` of the raw storage at the place, `i` the value of that local.
    Slot(Box<Place<T>>, usize),
    /// The value a lent slot or closure capture (`Ty::Lent`) points at.
    Through(Box<Place<T>>),
    /// The field at walk `w`'s current index (check.md 5.3a): link makes it a `Field`.
    Walked(T::Walk, Box<Place<T>>, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr<T: IrStage> {
    pub kind: EK<T>,
    pub ty: T,
    /// The node it was lowered from, 0 for one the compiler made.
    pub site: Site,
}
#[derive(Clone, Debug, PartialEq)]
pub enum EK<T: IrStage> {
    Int(i64),
    /// A body's read of a value parameter `P` of type `T` (`Mod<P>`'s modulus), an `Int`.
    /// Link gives it the constant its instance's argument holds, so no instance keeps it.
    TypeValue(T),
    /// An `F64` constant, by its bits.
    F64(u64),
    Bool(bool),
    /// Whether the instance keeps check `name`, where no `with checks(..)` decides it: the
    /// condition of an `If` whose arms are the code with the check and without (W3c).
    Kept(T::Kept, cpl_base::build::CheckName),
    Unit,
    Copy(Place<T>),
    /// Ownership only: the last read of an owned local's heap value (R05.5.3). The C++ moves
    /// it out; the runtimes, whose storage is shared, read it as a `Copy`.
    Move(Place<T>),
    /// Instance IR before ownership only: a heap place passed to a call (R4, R11). Ownership
    /// makes it a copy taken here, or else a view from the call's start where `true`, or a read.
    Pass(Place<T>, bool, Site),
    /// A reference to a `var`, for a closure to capture. The closure is then lent.
    AddrOf(Place<T>),
    /// A heap parameter stored in a struct the fn returns, which lends it (R05.5.3): the slot
    /// points at the caller's value instead of copying it. A plain value is copied.
    Lent(Place<T>),
    /// The characters of a string literal, as storage.
    Text(String),
    MakeStruct(Vec<Expr<T>>),
    /// `T(each for _ in fields(T))` checked once: link makes it a `MakeStruct` of `each` at
    /// each field of `of`, with walk `walk` at that field's index (check.md 5.3a).
    WalkBuild {
        gen: T::Walk,
        walk: u32,
        of: T,
        each: Box<Expr<T>>,
    },
    /// A closure value: its captures, in order. The closure is named by the type.
    MakeClosure(Vec<Expr<T>>),
    Inject(Box<Expr<T>>),
    Widen(Box<Expr<T>>),
    /// Canonical IR only: member `i` of a set, and the tag of a set value.
    MakeUnion(usize, Box<Expr<T>>),
    Tag(Place<T>),
    /// The size of a domain type. Resolved by the link step to a variable or a hidden parameter.
    DomLen(T),
    /// The integer of a domain type's first position. Resolved like `DomLen`.
    DomLo(T),
    /// How far a position of a domain type is held from its ordinal: a range's or `Int`'s are
    /// held as their integers, so its first one's; a declared domain's as ordinals, 0. Resolved
    /// by the link step to a constant.
    DomHeld(T),
    /// Whether a domain type is declared by a count alone (R10.2.2). Resolved by the link step
    /// to a constant.
    DomCounted(T),
    /// Generic IR only: whether a type meets a trait at its arguments (`if T: Tr<A>:`). The
    /// link step makes it a `Bool` and keeps only the branch it takes (R08.2.9).
    HasBound(T, TraitId, Vec<T>),
    Intr(Intr, Vec<Arg<T>>, Site),
    Call(Target<T>, Vec<Arg<T>>, Site),
    CallValue(Box<Expr<T>>, Vec<Arg<T>>, Site),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Arg<T: IrStage> {
    Value(Expr<T>),
    /// A place the callee reads where it is. Nothing writes it while the call runs.
    View(Place<T>),
    /// A place the callee may write.
    Lend(Place<T>),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Target<T: IrStage> {
    /// Generic IR: a declared fn with its type and set arguments.
    Fn(FnRef),
    /// Generic IR: the code of one test case.
    Case,
    /// Generic IR: a method of a bound, resolved per instance.
    Trait {
        tr: TraitId,
        /// The trait's arguments, which pick among a type's impls of it (`Into<Char>`).
        args: Vec<T>,
        method: crate::sym::Sym,
        self_ty: T,
        /// The fn's own type arguments, after `Self` and the trait's.
        targs: Vec<T>,
        /// The fn's own set arguments, as `FnRef::sets` before its result's: the impl's fn
        /// takes them after the impl's own.
        sets: Vec<SetTy>,
        /// The call's result type, whose function types carry the sets it passes the impl.
        ret: T,
        /// The trait's fn's context copy, as `FnRef::ctx`: the impl's copy under the same values.
        ctx: u64,
    },
    /// Instance IR: the instance to call.
    Inst(usize),
    /// The closure a generator value holds (R07.6.2). Each member of its set
    /// hands out items as `Hands::Lent`, known before canonicalization picks
    /// an instance and needed when ownership places the consumer's drops.
    Value(Box<Expr<T>>),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Stmt<T: IrStage> {
    Let(usize, Expr<T>),
    Assign(Place<T>, Expr<T>),
    Expr(Expr<T>),
    If(Expr<T>, Vec<Stmt<T>>, Vec<Stmt<T>>),
    /// `Loop(body, step, site)`: `continue` jumps to `step`; `site` is the source loop's body.
    Loop(Vec<Stmt<T>>, Vec<Stmt<T>>, Site),
    Switch(Expr<T>, Vec<Vec<Stmt<T>>>),
    Break,
    Continue,
    Return(Option<Expr<T>>),
    Check {
        kind: CheckKind,
        cond: Expr<T>,
        msg: String,
        site: Site,
    },
    /// A call to a generator or a lender. `body` is the caller's code the callee runs
    /// at its `Yield` or `LendOut`, in the caller's frame, with `var` bound.
    /// Leaving `body` early: a generator stops there; a lender runs the rest of itself first.
    Region {
        target: Target<T>,
        args: Vec<Arg<T>>,
        var: usize,
        lend: bool,
        /// A place binding's lend (`let p = mut a[i]`): it holds across the statements through
        /// `p`'s last use, not just one call's arguments (R05.7.7).
        bound: bool,
        body: Vec<Stmt<T>>,
        site: Site,
        /// The node of the source loop's body, where a message on the whole walk is placed.
        body_site: Site,
    },
    Yield(Expr<T>),
    LendOut(Place<T>),
    /// Ownership's release of the value a place holds: at an overwrite, or of a discarded
    /// value's temporary. The place holds no value after it until it is set again.
    Drop(Place<T>),
    /// A point a trace reports. Placed on instance IR, on request only.
    Event(EventPoint<T>),
    /// A condition that holds here, which lowering states for the facts (a `for` variable at
    /// or after its start). No backend runs it; the reference interpreter checks it.
    Fact(Expr<T>),
    /// A `fields` walk checked once: link runs `body` once per field of `of`, with walk `walk`
    /// at that field's index (check.md 5.3a).
    Walk {
        gen: T::Walk,
        walk: u32,
        of: T,
        body: Vec<Stmt<T>>,
    },
}

/// A bound test `if T: Trait<args>:` and whether the code it guards is its taken branch.
pub type Guard = (Ty, TraitId, Vec<Ty>, bool);

/// A global as lowering declares it: its type, and its binding's facts, the counterpart of a
/// local's in `Func::names`, `vars` and `temps`.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalDecl<T> {
    pub ty: T,
    pub row: GlobalRow,
}

/// A global binding's facts: its name, whether it is a top-level binding of the file rather
/// than one inside a block, a `var`, or a temporary the compiler made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalRow {
    pub name: String,
    pub top: bool,
    pub mutable: bool,
    pub temp: bool,
    /// The top-level value (R02.10.3) the global holds, which a body names by key.
    pub binds: Option<crate::ty::TopValueId>,
}

impl GlobalRow {
    /// A file-level immutable binding keeps its value across calls and
    /// yields. Temporaries and bindings inside loops can be filled again.
    pub fn fixed(&self) -> bool {
        self.top && !self.mutable && !self.temp
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Func<T: IrStage> {
    pub cpp: Option<cpl_ty::intr::CppBody>,
    pub key: FuncKey,
    pub name: String,
    /// Local index and how the fn takes it.
    pub params: Vec<(usize, Mode)>,
    /// For a lambda: how many leading params are captures.
    pub n_captures: usize,
    /// For a lambda: the copy of the fn it is written in, or the top level or case.
    pub maker: Option<FuncKey>,
    pub locals: Vec<T>,
    /// What a message calls each local: its name in the source, empty for a temp.
    pub names: Vec<String>,
    /// Which locals are temporaries the compiler made rather than bindings the program names;
    /// a local past the end is one.
    pub temps: Vec<bool>,
    /// Which locals are `var`s: a `var` made from a place is its own copy (R05.3.1).
    pub vars: Vec<bool>,
    /// Per param, set by ownership: nothing writes it and it has a heap part, so the callee
    /// reads it where the caller has it instead of taking a copy (R1).
    pub views: Vec<bool>,
    /// Per local, set by ownership: it holds a lent value (a lent or viewed param, a lent item,
    /// a view), which stays its source's: never released or moved, and copied into it as bits.
    pub lent: Vec<bool>,
    /// Set by ownership: the locals the frame releases when the fn leaves, every one that
    /// may hold storage but the lent parameters.
    pub drops: Vec<usize>,
    pub body: Vec<Stmt<T>>,
    pub ret: T,
    /// Set for a generator or a lender: how it hands the caller's code a value, and its type.
    pub region: Option<(Hands, T)>,
    /// Whether it is written in the user's file: std's fns and the ones the compiler makes
    /// are not, and a trace shows none of them (Rtrace.1). No line: a fn's lowered form does
    /// not change when lines above it do.
    pub written: bool,
    /// Where each of its sites (`Site`) is.
    pub sites: Vec<crate::ids::SourceId>,
    /// Per site, what a trap there names: its number in `Program::origins`, 0 for none (site 0,
    /// std, a derived impl). Lowering marks a site of the user's file 1, and link numbers them.
    pub origins: Vec<u32>,
    /// What a trap's call stack calls it: `f`, `Box.at`, `top level`.
    pub shown: String,
    /// The operation the engines and C++ run in place of a call (`@fast(op)` on a fn with
    /// a body); the reference interpreter runs the body. The body is what the fn means: the
    /// op only computes it faster, and `fast_ops_agree_with_their_bodies` checks the two
    /// equal on every runner.
    pub fast: Option<Intr>,
    /// For a lambda: the bound tests around where it is written, each with the branch it is
    /// in. An instance where one decides the other way never makes it (R08.2.9).
    pub guards: Vec<Guard>,
    /// Set by link on an instance: per local, what its type is in the generic fn.
    pub declared: Vec<Declared>,
    /// For a lambda: put where a written fn type promises an owned result (decision 782), so
    /// its result may not borrow what it uses.
    pub owned_result: bool,
    /// For a lambda: written `move`, so it owns what it captures (R05.10.15); any other
    /// closure lends its heap captures and copies (R05.10.16).
    pub moving: bool,
}

impl<T: IrStage> Func<T> {
    /// Whether local `l` holds a lent value (`lent`); a local made after ownership set it is
    /// owned.
    pub fn is_lent(&self, l: usize) -> bool {
        self.lent.get(l).copied().unwrap_or(false)
    }
}

/// What a local's type is in the generic fn an instance comes from, which instancing
/// substitutes away: link records it, so ownership reads the instance alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    /// Its type holds a type parameter: each instance copies such a value itself (R05.2.2).
    pub of_param: bool,
    /// It is written as a fn value, not as a type parameter's type an instance makes one.
    pub fn_value: bool,
    /// For a struct of type parameters: its fields of a type parameter's type.
    pub param_fields: Vec<usize>,
}
impl Declared {
    /// What `t` declares, given each struct's declared field types.
    pub fn of(t: &Ty, fields: &dyn Fn(StructId) -> Vec<Ty>) -> Declared {
        fn has(t: &Ty) -> bool {
            match t {
                Ty::Param(_) => true,
                Ty::Struct(_, ts, _) => ts.iter().any(has),
                Ty::Raw(t) | Ty::Ref(t) | Ty::Mut(t) | Ty::Lends(t) | Ty::RangeTo(t, ..) => has(t),
                _ => false,
            }
        }
        let param_fields = match t {
            Ty::Struct(s, ts, _)
                if !ts.is_empty() && ts.iter().all(|t| matches!(t, Ty::Param(_))) =>
            {
                (fields(*s).iter().enumerate())
                    .filter(|(_, f)| matches!(f, Ty::Param(_)))
                    .map(|(i, _)| i)
                    .collect()
            }
            _ => Vec::new(),
        };
        Declared {
            of_param: has(t),
            fn_value: matches!(t, Ty::Fn(..) | Ty::Clo(_)),
            param_fields,
        }
    }
}

/// Calls `f` on every place a block names, outermost first: read, written, lent, viewed or
/// addressed. A `let`'s local and a region's variable come as `Place::Local`, and a local
/// `f` leaves them is their new one.
/// Where `f` runs code the checker could not type: each `CheckKind::Untyped` trap's site.
pub fn untyped_sites<T: IrStage>(f: &Func<T>) -> Vec<&crate::ids::SourceId> {
    fn block<T: IrStage>(b: &[Stmt<T>], out: &mut Vec<Site>) {
        for s in b {
            match s {
                Stmt::Check {
                    kind: CheckKind::Untyped,
                    site,
                    ..
                } => out.push(*site),
                Stmt::If(_, x, y) | Stmt::Loop(x, y, _) => {
                    block(x, out);
                    block(y, out);
                }
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| block(a, out)),
                Stmt::Region { body, .. } => block(body, out),
                _ => {}
            }
        }
    }
    let mut sites = Vec::new();
    block(&f.body, &mut sites);
    sites
        .iter()
        .filter_map(|s| f.sites.get(*s as usize))
        .collect()
}

pub fn visit_places<T: IrStage>(b: &mut [Stmt<T>], f: &mut impl FnMut(&mut Place<T>)) {
    fn local<T: IrStage>(l: &mut usize, f: &mut impl FnMut(&mut Place<T>)) {
        let mut p = Place::Local(*l);
        f(&mut p);
        if let Place::Local(x) = p {
            *l = x;
        }
    }
    /// A place, then the locals its slots index by.
    fn place<T: IrStage>(p: &mut Place<T>, f: &mut impl FnMut(&mut Place<T>)) {
        f(p);
        let mut at = p;
        loop {
            at = match at {
                Place::Slot(b, i) => {
                    local(i, f);
                    b
                }
                Place::Field(b, _)
                | Place::Variant(b, _)
                | Place::Deref(b)
                | Place::Through(b)
                | Place::Walked(_, b, _) => b,
                Place::Local(_) | Place::Global(_) | Place::Named(_) => break,
            };
        }
    }
    fn args<T: IrStage>(xs: &mut [Arg<T>], f: &mut impl FnMut(&mut Place<T>)) {
        for a in xs {
            match a {
                Arg::Value(v) => expr(v, f),
                Arg::View(p) | Arg::Lend(p) => place(p, f),
            }
        }
    }
    fn expr<T: IrStage>(e: &mut Expr<T>, f: &mut impl FnMut(&mut Place<T>)) {
        match &mut e.kind {
            EK::Copy(p)
            | EK::Move(p)
            | EK::Pass(p, ..)
            | EK::AddrOf(p)
            | EK::Lent(p)
            | EK::Tag(p) => place(p, f),
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter_mut().for_each(|x| expr(x, f)),
            EK::WalkBuild { each, .. } => expr(each, f),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
            EK::Intr(_, xs, _) | EK::Call(_, xs, _) => args(xs, f),
            EK::CallValue(g, xs, _) => {
                expr(g, f);
                args(xs, f);
            }
            EK::Int(_)
            | EK::F64(_)
            | EK::Bool(_)
            | EK::Kept(..)
            | EK::Unit
            | EK::Text(_)
            | EK::DomLen(_)
            | EK::DomLo(_)
            | EK::DomHeld(_)
            | EK::DomCounted(_)
            | EK::TypeValue(_)
            | EK::HasBound(..) => {}
        }
    }
    for s in b {
        match s {
            Stmt::Let(l, e) => {
                local(l, f);
                expr(e, f);
            }
            Stmt::Assign(p, e) => {
                place(p, f);
                expr(e, f);
            }
            Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) | Stmt::Check { cond: e, .. } => {
                expr(e, f)
            }
            Stmt::Return(e) => e.iter_mut().for_each(|e| expr(e, f)),
            Stmt::If(c, x, y) => {
                expr(c, f);
                visit_places(x, f);
                visit_places(y, f);
            }
            Stmt::Loop(x, y, _) => {
                visit_places(x, f);
                visit_places(y, f);
            }
            Stmt::Walk { body, .. } => visit_places(body, f),
            Stmt::Switch(c, arms) => {
                expr(c, f);
                arms.iter_mut().for_each(|a| visit_places(a, f));
            }
            Stmt::Region {
                args: xs,
                var,
                body,
                ..
            } => {
                args(xs, f);
                local(var, f);
                visit_places(body, f);
            }
            Stmt::LendOut(p) | Stmt::Drop(p) => place(p, f),
            Stmt::Event(EventPoint { vals: xs, .. }) => xs.iter_mut().for_each(|x| expr(x, f)),
            Stmt::Break | Stmt::Continue => {}
        }
    }
}

/// Whether `b` writes local `l` or lets anything else write it: assigns it or a part, lends
/// it, takes its address or lends it out.
pub fn writes<T: IrStage>(b: &[Stmt<T>], l: usize) -> bool {
    touches(b, l, Touch::Any)
}
/// Whether `b` itself writes local `l`: assigns it or a part, lends it or lends it out. Taking
/// its address does not count.
pub fn sets<T: IrStage>(b: &[Stmt<T>], l: usize) -> bool {
    touches(b, l, Touch::Set)
}
/// Whether `b` takes the address of local `l`, after which any call may write it.
pub fn addressed<T: IrStage>(b: &[Stmt<T>], l: usize) -> bool {
    touches(b, l, Touch::Addr)
}
/// Which touches of a local count: writes, address-takings, or both.
#[derive(Clone, Copy, PartialEq)]
enum Touch {
    Set,
    Addr,
    Any,
}
fn touches<T: IrStage>(b: &[Stmt<T>], l: usize, all: Touch) -> bool {
    let at = |p: &Place<T>| all != Touch::Addr && p.local() == Some(l);
    b.iter().any(|s| match s {
        Stmt::Let(x, e) => (all != Touch::Addr && *x == l) || touches_in(e, l, all),
        Stmt::Assign(p, e) => at(p) || touches_in(e, l, all),
        Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) => touches_in(e, l, all),
        Stmt::Return(e) => e.as_ref().is_some_and(|e| touches_in(e, l, all)),
        Stmt::If(c, a, b) => touches_in(c, l, all) || touches(a, l, all) || touches(b, l, all),
        Stmt::Loop(a, b, _) => touches(a, l, all) || touches(b, l, all),
        Stmt::Walk { body, .. } => touches(body, l, all),
        Stmt::Switch(c, arms) => touches_in(c, l, all) || arms.iter().any(|a| touches(a, l, all)),
        Stmt::Check { cond, .. } => touches_in(cond, l, all),
        Stmt::Event(EventPoint { vals: vs, .. }) => vs.iter().any(|v| touches_in(v, l, all)),
        Stmt::Region { args, body, .. } => touches_args(args, l, all) || touches(body, l, all),
        Stmt::LendOut(p) | Stmt::Drop(p) => at(p),
        Stmt::Break | Stmt::Continue => false,
    })
}
fn touches_in<T: IrStage>(e: &Expr<T>, l: usize, all: Touch) -> bool {
    match &e.kind {
        EK::AddrOf(p) | EK::Lent(p) => all != Touch::Set && p.local() == Some(l),
        EK::Intr(_, args, _) | EK::Call(_, args, _) => touches_args(args, l, all),
        EK::CallValue(f, xs, _) => touches_in(f, l, all) || touches_args(xs, l, all),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().any(|x| touches_in(x, l, all)),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => touches_in(x, l, all),
        _ => false,
    }
}
pub fn writes_args<T: IrStage>(args: &[Arg<T>], l: usize) -> bool {
    touches_args(args, l, Touch::Any)
}
fn touches_args<T: IrStage>(args: &[Arg<T>], l: usize, all: Touch) -> bool {
    args.iter().any(|a| match a {
        Arg::Value(v) => touches_in(v, l, all),
        Arg::Lend(p) => all != Touch::Addr && p.local() == Some(l),
        Arg::View(_) => false,
    })
}

impl<T: IrStage> Place<T> {
    /// The local a place is part of.
    pub fn local(&self) -> Option<usize> {
        match self {
            Place::Local(l) => Some(*l),
            Place::Global(_) | Place::Named(_) => None,
            Place::Field(b, _)
            | Place::Variant(b, _)
            | Place::Deref(b)
            | Place::Through(b)
            | Place::Walked(_, b, _)
            | Place::Slot(b, _) => b.local(),
        }
    }
    /// The variable a place is part of.
    pub fn root_mut(&mut self) -> &mut Place<T> {
        match self {
            Place::Field(b, _)
            | Place::Variant(b, _)
            | Place::Deref(b)
            | Place::Slot(b, _)
            | Place::Walked(_, b, _)
            | Place::Through(b) => b.root_mut(),
            p => p,
        }
    }
}

/// Whether evaluating `e` has no effect and cannot trap, so it may run earlier or later
/// than written: lowering's sequencing and ownership's temporaries both order by it.
pub fn pure<T: IrStage>(e: &Expr<T>) -> bool {
    match &e.kind {
        EK::Int(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Kept(..)
        | EK::Text(_)
        | EK::Unit
        | EK::Copy(_)
        | EK::Move(_)
        | EK::Pass(..)
        | EK::AddrOf(_)
        | EK::Lent(_)
        | EK::Tag(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::TypeValue(_)
        | EK::HasBound(..) => true,
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().all(pure),
        EK::WalkBuild { each, .. } => pure(each),
        EK::Inject(x) | EK::MakeUnion(_, x) => pure(x),
        // Widening is a branch once sets are known, so it is a statement of its own.
        EK::Widen(_) => false,
        EK::Intr(i, args, _) => {
            !crate::ops::can_fault(*i)
                && !i.effectful()
                && args.iter().all(|a| matches!(a, Arg::Value(v) if pure(v)))
        }
        EK::Call(..) | EK::CallValue(..) => false,
    }
}

/// Whether control leaves this block on every path, including jumps within a loop.
pub fn ends<T: IrStage>(stmts: &[Stmt<T>]) -> bool {
    match stmts.last() {
        Some(Stmt::Return(_) | Stmt::Break | Stmt::Continue) => true,
        Some(Stmt::Check { cond, .. }) => matches!(cond.kind, EK::Bool(false)),
        Some(Stmt::If(_, a, b)) => ends(a) && ends(b),
        Some(Stmt::Switch(_, arms)) => !arms.is_empty() && arms.iter().all(|a| ends(a)),
        // A loop nothing breaks out of, as `while true` is, only leaves by `return`.
        Some(Stmt::Loop(body, step, _)) => !breaks(body) && !breaks(step),
        _ => false,
    }
}

/// Whether a `break` in `stmts` can leave the loop around them.
fn breaks<T: IrStage>(stmts: &[Stmt<T>]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Break => true,
        Stmt::If(_, a, b) => breaks(a) || breaks(b),
        Stmt::Switch(_, arms) => arms.iter().any(|a| breaks(a)),
        // A generator consumes its own break. A lender passes it back
        // to the enclosing loop after finishing the lend.
        Stmt::Region { lend, body, .. } => *lend && breaks(body),
        _ => false,
    })
}

/// How a generator or lender hands the caller's code its value (R05.9.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hands {
    /// `yields T`: each item moves into the loop variable, which the caller then owns.
    Owned,
    /// `yields lends T`: each item is borrowed from what the walk lends; the caller never
    /// releases it.
    Lent,
    /// `lends T`: a lender's cell, the caller's code reading and writing it in place.
    Cell,
    /// `yields T` of a `T` with a `var` field: each item is a place of the generator's
    /// (`LendOut`), which the loop may write but not move for one turn and the generator then
    /// reads back (R06.3.4).
    Steered,
}

impl Hands {
    /// How a fn declared a lender (`cell`) or a generator, its items lent or `steered`
    /// (written by the loop), hands.
    pub fn of(cell: bool, lends: bool, steered: bool) -> Hands {
        match (cell, lends, steered) {
            (true, _, _) => Hands::Cell,
            (false, true, _) => Hands::Lent,
            (false, false, true) => Hands::Steered,
            (false, false, false) => Hands::Owned,
        }
    }
}

#[cfg(test)]
mod tests;
