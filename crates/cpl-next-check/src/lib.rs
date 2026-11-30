//! Contract 3: declarations -> typed tree. Decides every type, target and
//! conversion. Nothing after this infers anything.
use crate::diag::Msg;
use crate::ir::CheckKind;
use crate::ty::*;
use cpl_diag::Span;
use cpl_next_decls::decls::{self, ImplDecl, Impls, ModId, Named, Owner, Role, SelfMode, TraitRef};
use cpl_next_decls::sym::{Sym, Syms};
use cpl_next_decls::views::{self as views, Items, TypeTables};
use cpl_next_decls::{diag, kind_name, modules, records};
use cpl_next_ir::build::{Build, CheckName, Checks, Entry};
use cpl_next_ir::ids::{ItemId, ItemKey};
use cpl_next_ir::order::Ordered;
use cpl_next_ir::ty::RangeRef;
pub use cpl_next_ir::ty::{DomBody, DomId};
use cpl_next_ir::unbuilt::Unbuilt;
use cpl_next_ir::{ir, ops, ty};
use cpl_next_syntax::ast::{self as next, AstNode};
use cpl_next_syntax::fall_through;
use cpl_next_syntax::grammar::Decorator;
use cpl_next_syntax::ops::{BinOp, CmpOp, UnOp};
use std::collections::HashMap;
use std::collections::HashSet;

mod assign;
mod call;
mod cases;
mod domain;
pub use domain::Domains;
mod entry;
mod expr;
mod fields;
mod free;
mod growing;
pub use free::{free_vars, group_free};
mod from_op;
mod index;
mod instances;
pub use instances::{BodyAnswer, CopyAsk, InstanceAnswer};
mod labels;
mod lambda;
mod list;
mod loops;
mod member;
mod memo;
mod name;
mod nest;
use nest::Vars;
mod oblige;
mod pattern;
mod place;
mod question;
mod range;
mod recipe;
mod stmt;
mod synth;
mod targs;
mod top;
mod types;
pub use types::{ItemTypes, TyId, TypeFacts, TypeView};
mod unify;
pub use unify::{settled, show_ty};
mod variants;
mod zonk;

/// Why a type must meet a trait, which names the verdict when it does not.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Origin {
    /// A bound a fn or impl states.
    Bound,
    /// What a bound's trait says of an associated type it hides: met by a parameter as stated,
    /// asked of any other type only to fix its hidden arguments (`FnDecl::implied`).
    Implied,
    /// `T(x)`: `x` is converted by its impl of the `@role(convert)` trait (R04.2.28).
    Convert,
    /// `T(x)` where `T`'s `new` takes nothing: without a conversion, `x` is one argument too
    /// many (R02.6.3, R07.8.1).
    Construct,
}

pub use cpl_next_ir::whole::VarRef;

#[derive(Clone, Debug)]
pub struct TExpr {
    pub kind: TK,
    pub ty: Ty,
    pub span: Span,
}
impl TExpr {
    /// Calls `f` on this expression and then on each expression inside it, in source order.
    pub fn each<'a>(&'a self, f: &mut dyn FnMut(&'a TExpr)) {
        f(self);
        let arg = |a: &'a TArg| match a {
            TArg::Value(e) | TArg::Mut(e) => e,
        };
        match &self.kind {
            TK::Int(_) | TK::Float(_) | TK::Bool(_) | TK::Unit | TK::Var(_) | TK::FnItem(_) => {}
            TK::Itself(_) | TK::ReadInt | TK::DomLen(_) | TK::DomCounted(_) | TK::TypeValue(_) => {}
            TK::HasBound(..) | TK::Text(_) | TK::Unset | TK::Error => {}
            TK::Call { recv, args, .. } | TK::CallTrait { recv, args, .. } => {
                (recv.iter().map(|r| arg(r)))
                    .chain(args.iter().map(arg))
                    .for_each(|e| e.each(f));
            }
            TK::CallValue { callee, args } => {
                callee.each(f);
                args.iter().for_each(|a| arg(a).each(f));
            }
            TK::Struct(es) => es.iter().for_each(|e| e.each(f)),
            TK::Lambda { body, .. } => body.each(f),
            TK::Field(e, _) | TK::Inject(e) | TK::Widen(e) | TK::Owned(e) | TK::Pack(e) => {
                e.each(f)
            }
            TK::Elem(e) | TK::Not(e) | TK::Neg(e) | TK::ToU64(e) | TK::ToI128(e) => e.each(f),
            TK::DomFrom(_, e, _) | TK::CutOrd(_, e) | TK::DomNth(_, e) | TK::DomHas(_, e) => {
                e.each(f)
            }
            TK::DomOrd(e) | TK::CharOf(e) | TK::CodeOf(e) | TK::Ordinal(e) => e.each(f),
            TK::Variant(_, e) | TK::Tag(e) | TK::Payload(e, _) => e.each(f),
            TK::Slot(a, b) | TK::Bin(_, a, b) | TK::Cmp(_, a, b) => {
                a.each(f);
                b.each(f);
            }
            TK::If(c, t, e) => [c, t, e].iter().for_each(|x| x.each(f)),
            TK::Block(stmts, tail) => {
                stmts.iter().for_each(|s| s.each(f));
                tail.iter().for_each(|e| e.each(f));
            }
        }
    }
}

impl TStmt {
    /// Calls `f` on each expression in this statement, in source order, as [`TExpr::each`].
    pub fn each<'a>(&'a self, f: &mut dyn FnMut(&'a TExpr)) {
        match self {
            TStmt::Let(_, e) | TStmt::Expr(e) | TStmt::Yield(e) | TStmt::LendOut(e) => e.each(f),
            TStmt::Assert(e, ..) => e.each(f),
            TStmt::Assign(a, b) | TStmt::While(a, b) => {
                a.each(f);
                b.each(f);
            }
            TStmt::For(_, a, b, c) => [a, b, c].iter().for_each(|e| e.each(f)),
            TStmt::Return(e) => e.iter().for_each(|e| e.each(f)),
            TStmt::Break | TStmt::Continue | TStmt::Item(_) | TStmt::Checks(_) => {}
            TStmt::Cases(e, stmts) => {
                e.iter().for_each(|e| e.each(f));
                stmts.iter().for_each(|s| s.each(f));
            }
            TStmt::Region {
                recv, args, body, ..
            } => {
                for a in recv.iter().map(|r| &**r).chain(args) {
                    let (TArg::Value(e) | TArg::Mut(e)) = a;
                    e.each(f);
                }
                body.each(f);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub enum TK {
    Int(i64),
    /// An `F64` literal, by its bits.
    Float(u64),
    Bool(bool),
    Unit,
    Var(VarRef),
    Field(Box<TExpr>, usize),
    Call {
        f: FnRef,
        recv: Option<Box<TArg>>,
        args: Vec<TArg>,
    },
    /// A fn of a bound, chosen per instance by `self_ty`: the receiver's type, or `T` in
    /// `T.zero`, a fn without `self` (`recv: None`).
    CallTrait {
        tr: TraitRef,
        method: Sym,
        recv: Option<Box<TArg>>,
        self_ty: Box<Ty>,
        /// The fn's own type arguments, after `Self` and the trait's (`S` of `fn mask<S>`).
        targs: Box<[Ty]>,
        /// The fn's own set arguments, the ones its function parameters' values are put in
        /// (`of = x => x`); its result's travel in the call's type.
        sets: Box<[SetTy]>,
        args: Vec<TArg>,
        /// The trait's fn's context copy the call makes, as `FnRef::ctx` (R09.1.3).
        ctx: u64,
    },
    CallValue {
        callee: Box<TExpr>,
        args: Vec<TArg>,
    },
    Struct(Vec<TExpr>),
    Lambda {
        id: LambdaId,
        params: Vec<LocalId>,
        body: Box<TExpr>,
    },
    FnItem(FnRef),
    /// A lambda's own value, named in its body by the `let` it is bound to (R06.2.3).
    Itself(LambdaId),
    /// A closure flows into a function-value slot.
    Inject(Box<TExpr>),
    /// A function value flows into a slot whose set is larger.
    Widen(Box<TExpr>),
    /// A value read into a temporary of its own: a heap place is copied, not lent (R01.6.4).
    Owned(Box<TExpr>),
    /// A variadic `..xs` argument's tuple or record: like any argument, each place it packs
    /// is lent for the call, not moved in.
    Pack(Box<TExpr>),
    /// `s[i]`: the element its `Indexed.at` call reads, in place in `s` (R05.3.5).
    Elem(Box<TExpr>),
    /// `buf[i]` on core's raw storage: cell `i`, a place a container's `IndexedMut` lends (R05.3.5).
    Slot(Box<TExpr>, Box<TExpr>),
    Bin(BinOp, Box<TExpr>, Box<TExpr>),
    Cmp(CmpOp, Box<TExpr>, Box<TExpr>),
    Not(Box<TExpr>),
    Neg(Box<TExpr>),
    /// `U64(x)`: an `Int`'s two's-complement bits.
    ToU64(Box<TExpr>),
    /// An `Int` beside an `I128`, widened to one.
    ToI128(Box<TExpr>),
    If(Box<TExpr>, Box<TExpr>, Box<TExpr>),
    Block(Vec<TStmt>, Option<Box<TExpr>>),
    ReadInt,
    /// The size of a domain type: `D.count`.
    DomLen(Ty),
    /// `P` of `Mod<P>`, a value parameter, read as a value: link gives it its instance's constant.
    TypeValue(Ty),
    /// Whether a domain type is declared by a count alone: `D.counted` (R10.2.2).
    DomCounted(Ty),
    /// `D(i)`: an Int becomes a value of the domain, checked.
    DomFrom(Ty, Box<TExpr>, CheckKind),
    /// An Int as a cut of the domain: how many positions come before it, checked (R04.4.25).
    CutOrd(Ty, Box<TExpr>),
    /// `D.nth(k)`: the position `k` steps into `D`, checked; of a type that is not a domain, `k`.
    DomNth(Ty, Box<TExpr>),
    /// `x in D`: whether the integer `x` is a position of `D`.
    DomHas(Ty, Box<TExpr>),
    /// `if T: Tr<A>:`: whether `T` meets the bound, decided per instance (R08.2.9).
    HasBound(Ty, TraitRef),
    /// `Int(v)`: the integer of a position, 1 for the first of `1..=n`.
    DomOrd(Box<TExpr>),
    /// The characters of a string literal, as `Raw<Char>`.
    Text(String),
    /// `Char(i)` once `i` is known to be in `0..=127`.
    CharOf(Box<TExpr>),
    /// `Int(c)`: a character's code.
    CodeOf(Box<TExpr>),
    /// A slot with no value yet: the payload of `None`.
    Unset,
    /// `v.ord`: how many positions come before this one (R04.2.22).
    Ordinal(Box<TExpr>),
    /// Variant `i` of an enum, with its payload struct.
    Variant(usize, Box<TExpr>),
    /// Which variant an enum value is.
    Tag(Box<TExpr>),
    /// The payload of variant `i` of an enum place, which must be that variant.
    Payload(Box<TExpr>, usize),
    Error,
}
#[derive(Clone, Debug)]
pub enum TArg {
    Value(TExpr),
    /// A place lent for the call.
    Mut(TExpr),
}
/// What a `Region` calls: a fn, or a method of a type parameter's bound whose impl each
/// instance picks.
#[derive(Clone, Debug)]
pub enum Callee {
    Fn(FnRef),
    Trait(TraitRef, Sym),
    /// A generator value's closure (R07.6.2).
    Value(Box<TExpr>),
}

#[derive(Clone, Debug)]
pub enum TStmt {
    Let(VarRef, TExpr),
    Assign(TExpr, TExpr),
    Expr(TExpr),
    While(TExpr, TExpr),
    For(VarRef, TExpr, TExpr, Box<TExpr>),
    Return(Option<TExpr>),
    Assert(TExpr, String, Span, CheckKind),
    Break,
    Continue,
    /// `@!multitest`: the code below it runs once per test case, `count` times, or while the
    /// input has a token left when there is no count. A `return` in it ends the case.
    Cases(Option<TExpr>, Vec<TStmt>),
    /// Top-level code only: the statements after this one, to the end of the block, are from
    /// the item that starts at this offset in the source. Their spans are relative to it.
    Item(ItemId),
    /// The checks kept from here to the end of the block (R09.4): `with checks(..)` and
    /// `unchecked:` set them, and lowering leaves out each check they do not keep.
    Checks(Checks),
    /// In a generator: hand a value to the caller's loop body.
    Yield(TExpr),
    /// In a lender: hand a place to the caller's code; the rest of the fn runs after it.
    LendOut(TExpr),
    /// A call that takes the code in `body` and runs it at its `yield` or `lend`, with `var` bound.
    Region {
        callee: Callee,
        recv: Option<Box<TArg>>,
        args: Vec<TArg>,
        var: VarRef,
        lend: bool,
        body: TExpr,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub name: String,
    pub ty: Ty,
    /// A top-level binding of the file, as opposed to one inside a block.
    pub top: bool,
    /// Declared with `var`: a closure that uses it shares it.
    pub mutable: bool,
    /// Bound by `let`: it cannot be assigned.
    pub fixed: bool,
    /// The `let` that bound it, which a fix writes `var` over.
    pub let_at: Option<cpl_next_ir::ids::SourceId>,
    /// Made by the checker, not named by the program: no suggestion or fix names it.
    pub synthetic: bool,
    /// Storage no binding of the program names (a checker's slot or temporary, a `_`
    /// parameter): ownership treats it as a temporary.
    pub temp: bool,
    /// The top-level value (R02.10.3) whose global it is, which a body names by key.
    pub binds: Option<cpl_next_ir::ty::TopValueId>,
}
/// Trait `tr`'s impls the program keeps, in decls.
fn live_impls<'a>(items: &'a dyn Items, tr: TraitId) -> impl Iterator<Item = &'a ImplDecl> + 'a {
    (items.impls_by_trait(tr).iter())
        .filter(move |&&k| items.live(k))
        .map(move |&k| items.imp(k))
}
/// The global a top-level value's `let` binds, before its type is known.
fn top_global(syms: &Syms, t: &cpl_next_decls::decls::TopValue) -> Local {
    Local {
        binds: None,
        name: syms.text(t.name).to_string(),
        ty: Ty::Error,
        top: true,
        mutable: t.mutable,
        fixed: false,
        let_at: None,
        synthetic: false,
        temp: false,
    }
}
/// A body's names for its result's fresh domains while it is zonked: a domain returned as the
/// result's `C` is `C` there, so the body's types name it once, as the body domain whose ends
/// it reads (R02.9.3). Lowering reads each value the body returns as the result's type.
#[derive(Default)]
struct AsBody {
    /// Each such `C` and the body domain it is.
    doms: Vec<(DomId, DomId)>,
}
/// A library const's answer: its global's row, its checked initializer and the lambdas in it.
pub struct ConstAnswer {
    pub row: Local,
    pub typed: TypedFn,
    pub lambdas: HashMap<LambdaId, LambdaInfo>,
}

#[derive(Clone)]
pub struct TypedFn {
    pub self_local: Option<LocalId>,
    pub params: Vec<LocalId>,
    pub locals: Vec<Local>,
    pub body: TExpr,
    pub ret: Ty,
    /// What it yields or lends, with the sets its body gives a fn-typed result.
    pub region: Option<(bool, Ty)>,
    /// What each call must meet, over its own type parameters, that its body could not decide.
    pub requires: Vec<Requirement>,
    /// Each call the body makes: where, the callee, its type arguments.
    pub calls: Vec<(cpl_next_ir::ids::SourceId, FnId, Vec<Ty>)>,
    /// For a context copy: the values it is checked under, by context key and field, in
    /// that order (R09.1.4); empty for the fn itself and for an instance copy.
    pub ctx: Vec<CtxSetting>,
}

/// What a generic fn's body asks of its type parameters and leaves to each call to decide.
#[derive(Clone, Debug, PartialEq)]
pub enum Requirement {
    /// A `@reject`ed default the body takes (`origin`): a call where every `when` type is
    /// the one named is that error (R06.4.17).
    Rejected {
        when: Vec<(Ty, Ty)>,
        code: cpl_diag::Code,
        text: String,
        origin: cpl_next_ir::ids::SourceId,
    },
}
#[derive(Clone)]
pub struct LambdaInfo {
    pub params: Vec<Ty>,
    pub ret: Ty,
    /// The fn it sits in; `None` for a top-level statement.
    pub owner: Option<FnId>,
    /// A nested `fn`'s run of sibling `fn` statements, itself included; empty for a lambda.
    pub group: Vec<LambdaId>,
    /// What it yields: the closure a generator value walks (R07.6.2).
    pub yields: Option<Ty>,
    /// A nested `fn` with a jagged parameter: each parameter's name, and its written range when
    /// jagged; empty otherwise.
    pub written: Vec<(String, Option<next::Type>)>,
}
/// A range with run-time ends: the variables that hold them, each inclusive; `None` is an open end.
#[derive(Clone)]
struct RangeInfo {
    lo: Option<VarRef>,
    hi: Option<VarRef>,
    /// Where the type is written.
    at: Span,
}
#[derive(Clone)]
pub struct DomInfo {
    pub name: String,
    /// The variable that holds its size.
    pub len: VarRef,
    /// The variable that holds the integer of its first position.
    pub lo: VarRef,
    /// The least integer its first position can be and the greatest its last can be, when
    /// the types of its ends say: an integer literal outside these is never a position.
    pub within: (Option<i64>, Option<i64>),
    pub owner: Option<FnId>,
    /// How many positions it has, when both its ends are constants.
    pub count: Option<i64>,
    /// Its ends are characters, its positions their codes: `L(c)` takes a `Char` and `Char(l)`
    /// gives one back (R04.2.24).
    pub chars: bool,
    /// It is declared by a count alone (`domain E = [m]`), so `io.base` shifts it (R10.2.2).
    pub counted: bool,
    /// What a message calls it. Any but `Shown::Name` is an array axis's or a list's range,
    /// which no declaration names: its positions are plain `Int`s (R04.3.4).
    pub shown: Shown,
}

/// What a message calls a domain.
#[derive(Clone)]
pub enum Shown {
    Name,
    /// An anonymous domain's ends as written (`0..n`), when each is a literal or a name.
    Ends(String),
    /// An anonymous domain whose ends only the run knows.
    RunTimeEnds,
}

impl DomInfo {
    /// Whether no declaration names it: an array axis's or a list's range.
    pub fn anonymous(&self) -> bool {
        !matches!(self.shown, Shown::Name)
    }
    /// What a message calls it: its name, or an anonymous domain's ends as written, or what
    /// it is when only the run knows them.
    pub fn shown(&self) -> String {
        match &self.shown {
            Shown::Name => self.name.clone(),
            Shown::Ends(ends) => ends.clone(),
            Shown::RunTimeEnds => "a range with run-time ends".into(),
        }
    }
}

pub struct Typed {
    /// The checks the build keeps where no `with checks(..)` says otherwise (contract 0).
    pub checks: Checks,
    pub domains: Domains,
    /// The `Domain` and `Ordered` impls of each domain the check declared (decls' own aside).
    pub dom_rows: Vec<ImplDecl>,
    pub fns: HashMap<FnId, TypedFn>,
    /// The copies of `uses` fns checked under context values a call gave them: `FnRef::ctx`
    /// `k` is the `k`-th (R09.1.4).
    pub ctx_fns: Vec<(u64, FnId, TypedFn)>,
    pub globals: Vec<Local>,
    /// Each library const the program reads, by item: its row and its initializer's body.
    pub consts: Vec<(cpl_next_ir::ids::ItemNo, Local, TypedFn)>,
    pub main: Vec<TStmt>,
    pub lambdas: HashMap<LambdaId, LambdaInfo>,
    /// The closures a fn's body adds to its i-th set parameter, a callee's adds included.
    pub param_adds: HashMap<(FnId, usize), SetTy>,
    /// What the program puts in each global's set, `SetTy::Global(g, k)`.
    pub global_adds: HashMap<(usize, usize), SetTy>,
    /// Each call passing a set argument whose callee may add to it, and that argument's slot
    /// (`SetTy::AddedAt`). A call whose callee cannot add anything there is left out.
    pub call_adds: HashMap<AddedId, (FnRef, usize)>,
    pub errors: Vec<Msg>,
    /// The errors of each library fn reached only through a trait, said if an instance runs it.
    pub deferred: HashMap<FnId, Vec<Msg>>,
    /// The library fns reached only through a trait: what is wrong in one is said if it runs.
    pub quiet: HashSet<FnId>,
    pub ids: Ids,
    /// The fns each instance of which link reaches is checked on its own (R08.2.13).
    pub per_instance: std::collections::BTreeSet<ItemKey>,
}

enum SetVar {
    Link(usize),
    Root(Vec<Member>),
    Bound(SetTy),
}

/// One context a copy of a fn is made for: the context's key, its field, and the value's text.
pub type CtxSetting = (ItemKey, String, String);

/// A body by where it is written, never by the `FnId` naming it in one compile: what its
/// checked copies are kept under across edits (`Ids`), and the per-body store's key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BodyKey {
    /// The fn's item and its place among the fns that item writes (`FnDecl::at`).
    pub fn_: ItemKey,
    /// The contexts it is checked under, in their keys' order.
    pub frames: Vec<CtxSetting>,
    /// Where the impl is written that a trait's default method is checked for. A place, not
    /// an `ImplId`: an impl a body writes has none, and a place is relative to its item.
    pub at_impl: Option<cpl_next_ir::ids::SourceId>,
}

impl BodyKey {
    /// The fn whose body it is in this compile: the one use of its `FnId`.
    pub fn fn_id(&self, items: &dyn Items) -> Option<FnId> {
        items
            .fns_of(&self.fn_.item)
            .get(self.fn_.at as usize)
            .copied()
    }
}

/// The tables a body adds to, whose ids it names in its types.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Table {
    Lambda,
    Domain,
    Range,
    /// What a call's callee adds to one of its set arguments (`SetTy::AddedAt`).
    Added,
}

/// The ids a check gave what bodies make, kept for the check of an edited program
/// (`check`'s `prior`): a body the edit leaves alone names its lambdas, domains, ranges, set calls
/// and context copies as before.
#[derive(Clone, Default)]
pub struct Ids {
    /// The instance copies (R08.2.13), by body and type arguments (impl generics first, then
    /// the fn's own).
    pub insts: HashMap<(BodyKey, Vec<Ty>), u64>,
}

/// The key of fn `d`'s own body, checked under no context.
pub fn body_key(d: &decls::FnDecl) -> BodyKey {
    BodyKey {
        fn_: ItemKey {
            item: d.item.clone(),
            at: d.at,
        },
        frames: Vec::new(),
        at_impl: None,
    }
}

/// The number of a context or instance copy of a body: a hash of its key and type arguments
/// alone, so a copy is named the same whichever body asked for it first and in any load
/// (structure.md, "Keys and ids"). 0 is the generic body.
fn copy_of(key: &BodyKey, targs: Option<&[Ty]>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = cpl_next_ir::ids::StableHasher::new(0);
    (key, targs).hash(&mut h);
    h.finish().max(1)
}

struct Cx<'a> {
    /// The program's views, each read by key (incremental.md): `d` and `src` go once every
    /// read is on them.
    items: &'a dyn Items,
    names: &'a dyn views::Names,
    /// What items use that the slice does not build, said once a call reaches them.
    item_errors: &'a dyn views::ItemErrors,
    facts: &'a dyn views::FnFacts,
    bodies: &'a dyn views::Bodies,
    rows: &'a dyn views::RoleRows,
    /// The `@index`, `@coerce` and `@from_op` searches, each keyed by what it is for.
    marks: &'a dyn views::MarkSearches,
    role_structs: &'a dyn views::RoleStructs,
    shapes: &'a dyn views::Shapes,
    methods: &'a dyn views::Methods,
    doms: &'a dyn views::DomFacts,
    tables: &'a dyn TypeTables,
    syms: &'a Syms,
    /// The program's module.
    program: ModId,
    /// Each top-level value's item and name, in `top_values` order: the global a `let` fills.
    top_keys: Vec<(ItemId, Sym, cpl_next_ir::ty::TopValueId)>,
    /// Each block's `@memo` fn checked so far.
    /// The `Domain` and `Ordered` impls of each domain this check declares (R04.2).
    dom_rows: Vec<ImplDecl>,
    /// What a constant expression's value is, worked out by the driver's evaluator.
    values: &'a dyn Consts,
    /// The results `-> _` fns' bodies fix, each answered alone: the `ret` query.
    keyed: &'a dyn Keyed,
    /// The loaded modules the spans index, offset by `item`.
    /// Set variables being written out, to catch a set that contains itself.
    zonking: std::cell::RefCell<Vec<usize>>,
    cyclic: std::cell::Cell<bool>,
    /// A top-level domain a top-level statement named before the line declaring it.
    early: std::cell::Cell<Option<DomId>>,
    /// The keys of a `let w = s[lo..hi]` with literal ends, which prove a literal `w[k]` (R07.4.5).
    view_keys: HashMap<VarRef, (i128, i128)>,
    /// The judge the build is for, for its memory limit (R03.1.9).
    judge: Option<cpl_next_ir::build::Judge>,
    errors: Vec<Msg>,
    lambdas: HashMap<LambdaId, LambdaInfo>,
    /// Each lambda's, local domain's and range's id, by the copy of the fn it sits in and its
    /// place among that copy's: a body checked alone names them as the whole program's does.
    ids: Ids,
    /// Per table, the next id and how many the fn copy being checked has made.
    made: [u32; 4],
    /// The fn being checked's place among its item's fns, for the keys of its domains.
    fn_at: u32,
    /// The context copy of the fn being checked; 0 is the fn itself.
    copy: u64,
    /// The type arguments of the instance copy being checked (R08.2.13): each type parameter
    /// reads as its argument there.
    inst: Option<Vec<Ty>>,
    /// The fns whose body walks or builds a type parameter's fields: each instance a concrete
    /// call reaches is checked on its own (R08.2.13).
    per_instance: HashSet<FnId>,
    /// The instance copies checked from inside another body's check, for the driver to take.
    inst_fns: Vec<(u64, FnId, TypedFn)>,
    /// The type arguments the last instance copy was checked at, as it solved them.
    inst_done: Vec<Ty>,
    /// The instance copies being checked, outermost first: one reaching its own fn at a type
    /// that grows is reported, not checked (R08.2.13).
    inst_stack: Vec<(FnId, Vec<Ty>)>,
    /// What an instance copy found wrong inside its walks, each with its field (R08.2.13).
    walk_errs: Vec<Msg>,
    /// The chains of walks' instances that grow, said unless R08.2.10 says their calls grow.
    growth: Vec<Msg>,
    globals: Vec<Local>,
    global_names: HashMap<String, LocalId>,
    /// The global each top-level value (`Decls::top_values`, by `TopValueId`) binds, made before
    /// any body is checked so a fn's range type may end at it wherever the fn is (R02.10.3).
    top_slots: Vec<LocalId>,
    param_adds: HashMap<(FnId, usize), Vec<Member>>,
    /// What the top level and each body put in a global's set (`SetTy::Global`).
    global_adds: HashMap<(usize, usize), Vec<Member>>,
    /// `SetTy::AddedAt(i)`'s call and the slot of the set it passes there.
    added: HashMap<AddedId, (FnRef, usize)>,
    domains: Domains,
    /// A body domain and the result's `domain C` it was returned as, which it then stands for;
    /// or a result's `domain C` and the domain its caller bound it to (R02.9.3).
    fresh_eq: Vec<(DomId, DomId)>,
    /// While a finished body is zonked, how its types name a result's fresh domains (R02.9.3).
    as_body: std::cell::RefCell<AsBody>,
    /// The `let`s bound to the `None` value: comparing one with a `?T` tests presence (R02.4.5).
    none_lets: HashSet<VarRef>,
    ranges: HashMap<cpl_next_ir::ty::BodyRange, RangeInfo>,
    /// The signatures' ranges ending at top-level `let`s, each by where it is written, as the
    /// top level fills them (R02.10.3).
    top_ranges: HashMap<cpl_next_ir::ids::SourceId, RangeInfo>,
    /// The fns whose `_` result is being fixed by checking their bodies, innermost last.
    ret_busy: Vec<FnId>,
    /// Each fn's checked body, by the driver or by a caller needing its `_` result.
    fns: HashMap<FnId, TypedFn>,
    /// Fns a reference reached, to be checked.
    reached: Vec<FnId>,
    /// Library fns reached only as a trait's impl, or from one: what they use that the slice
    /// does not build refuses only a program whose instances run them.
    through_trait: Vec<FnId>,
    /// The trait fns whose impls' members are queued already.
    fanned_out: HashSet<FnId>,
    /// The types a checked tree has named, in the order they were first named, and the made
    /// fns of a type's derived impls a trait fn reached before any tree named the type: only
    /// a named type's values can reach them.
    named: std::cell::RefCell<(HashSet<StructId>, Vec<StructId>)>,
    unnamed: HashMap<StructId, Vec<(FnId, bool)>>,
    /// The types a library fn reached only through a trait named, by the type it is a member
    /// of: that fn runs only on a value of its type, so what it names is named once that is.
    held: HashMap<StructId, Vec<StructId>>,
    /// Each library `const`'s global, once its initializer is checked.
    /// Each library const a body read: its row and its initializer, checked as its own body.
    consts: HashMap<cpl_next_ir::ids::ItemNo, (Local, TypedFn)>,
    const_busy: HashSet<decls::ConstId>,
    /// The checks kept where the code being checked is (R09.4).
    checks_kept: Checks,
    /// The checks the build keeps, where nothing in the code says otherwise.
    checks: Checks,
    /// Each copy of a `uses` fn made so far, by the fn and the context values it is checked
    /// under; and those still to check.
    /// The context copies this check made, by `FnRef::ctx`.
    ctx_made: HashSet<u64>,
    ctx_pending: Vec<(FnId, u64, Vec<CtxFrame>, Vec<CtxSetting>)>,
    /// What checking the body at hand keeps: a body checked inside another one's check (a
    /// `_` result its caller needs, R02.9.3) gets its own.
    b: Body,
}

struct Body {
    doms: HashMap<Sym, Ty>,
    /// `type Z = Mod(p)`: each type a statement made from values, by its name (R03.5.1).
    types: HashMap<Sym, Ty>,
    /// The domains declared in the blocks being checked, innermost last (R02.9.2).
    block_doms: Vec<DomId>,
    /// The domains a binding owns, by the binding and the path to each in its value: `t`'s
    /// `Pre`, or `r`'s `tree.Pre` (R02.9.1).
    owned: HashMap<(VarRef, Vec<String>), DomId>,
    /// A block's `@memo` fn's `f.clear`, by the fn's binding (R06.4.1).
    memo_clears: HashMap<VarRef, VarRef>,
    decl: Option<FnId>,
    /// A library const's initializer: a body of its own, with locals, though no fn's.
    /// The library const whose initializer this body is.
    konst: Option<cpl_next_ir::ids::ItemNo>,
    generics: Vec<Sym>,
    n_sets: usize,
    locals: Vec<Local>,
    /// The names this body binds that no declaration gave.
    syms: BodySyms,
    scopes: Vec<HashMap<String, LocalId>>,
    /// How many scopes are open at top level: one, or more while a `let p = mut a[i]`'s held
    /// items run inside its lend, which are top-level items still (R05.3.4).
    top_depth: usize,
    self_local: Option<LocalId>,
    /// The value a struct's body reads its bare fields from as it is made (R04b.1.7).
    made: Option<VarRef>,
    /// Bounds calls must meet, with where: a type, the trait it must implement, and why.
    obligations: Vec<(Ty, decls::TraitRef, cpl_next_ir::ids::SourceId, Origin)>,
    /// Temporaries holding an input value whose parts are held to their types one by one.
    input_parts: std::collections::HashSet<VarRef>,
    /// The range each `let` keeps from its initializer, where it is known (R02.10.2).
    let_ranges: std::collections::HashMap<VarRef, (i64, i64)>,
    ret: Ty,
    /// What the fn being checked yields or lends.
    region: Option<(bool, Ty)>,
    /// How many loops enclose the statement being checked.
    loops: u32,
    /// The loop depth a `fields` walk's body is checked at, which no `break` may leave.
    fields_at: Option<u32>,
    /// The loops around this point that have a label or an `else:`, innermost last.
    loop_frames: Vec<labels::Frame>,
    /// The loop statement whose label and `else:` are being handled, by its start.
    framed: Option<u32>,
    /// Set while checking the one call that may be a generator or a lender.
    allow_region: bool,
    /// Set while checking `a[i]` of `a[i][j]`: the whole index's span and `j`'s (R01.8.5).
    indexed_again: Option<(Span, Span)>,
    /// Where a `min=` / `max=` checked as a statement puts its `Bool`, when it is a condition.
    kept: Option<VarRef>,
    /// The name a `let` binds the lambda being checked to; and the lambdas whose bodies see
    /// their own name, with the scope their parameters live in.
    recur: Option<String>,
    selves: Vec<(String, LambdaId, usize)>,
    /// The nested `fn`s of the blocks being checked, by the offset of their statement; and the
    /// one whose lambda is being made.
    group: Vec<(u32, Option<String>, LambdaId)>,
    /// Each use of a nested `fn` above its statement, with the names set at that point: every
    /// capture of the fn must be among them (R06.1.7).
    ahead: Vec<(LambdaId, String, Span, std::collections::BTreeSet<VarRef>)>,
    nested: Option<LambdaId>,
    /// Each list literal of `n` elements made a `[D]T` whose `D` nothing has fixed yet: unless
    /// its statement fixes it, `D` is the list's positions `0..n` (R04.4.30).
    list_doms: Vec<(Ty, usize, Span)>,
    /// Each call whose type argument was still unknown when the body was zonked, by where the
    /// call is, its fn and the parameter: nothing fixed it, so the call is E0806 (R01.3.4).
    unsolved: Vec<(cpl_next_ir::ids::SourceId, FnId, usize)>,
    /// Each call of a struct's own fn, by the struct and the call's type arguments: those the
    /// body leaves open take the struct's defaults before it is zonked (R08.2.5).
    defaulted: Vec<(StructId, Vec<Ty>)>,
    /// The parameter types of omitted defaulted arguments: a variable only they mention takes
    /// `Int` at the end, as a literal does (R08.2.11).
    omitted: Vec<Ty>,
    /// Each call that took a `@reject`ed default, by where it is: an error once the types it
    /// names are known to hold (R06.4.17).
    rejects: Vec<(cpl_next_ir::ids::SourceId, call::Rejected)>,
    /// Each call zonked so far: where, the callee, its type arguments.
    calls: Vec<(cpl_next_ir::ids::SourceId, FnId, Vec<Ty>)>,
    /// Each bound this body already said unmet, by site, root type and trait: the one bound a
    /// `where` and a default's impl both ask of a call's type is one error.
    unmet_said: std::collections::HashSet<(cpl_next_ir::ids::SourceId, Ty, TraitId)>,
    /// The leaves from inside a part of a value this body already reported (E0410).
    left_parts: HashSet<cpl_next_ir::ids::SourceId>,
    /// The names of items the checker refused: a use of one is downstream of that refusal.
    refused_names: std::collections::HashSet<String>,
    /// Where a bare name is being set by `x = v`, while its target is checked.
    assigning: Option<Span>,
    /// While a comprehension's filter is checked, each name an `is` in it binds, with the
    /// `is`'s value and pattern: the names are the test's own (decision 111).
    filter_is: Option<Vec<(String, Span, Span)>>,
    /// Those names while what the filter guards is checked: a use of one is told to bind it
    /// with `if let` (decision 111).
    is_only: Vec<(String, Span, Span)>,
    /// Set while converting the branches of an `if` into their common type: sets are joined, never merged.
    joining: bool,
    item: ItemId,
    /// The module whose names the code being checked sees.
    module: ModId,
    /// The `?` extents being checked, innermost last, and the statement right-hand side that is one.
    tries: Vec<question::Extent>,
    /// The bounds an `if T: Tr:` branch around this point has tested, of `T`'s parameter.
    assumed: Vec<(usize, TraitRef)>,
    rhs_extent: Option<Span>,
    /// The fields `with` lines set around the code being checked, innermost last (R09.1.2).
    frames: Vec<CtxFrame>,
    /// This body's type and set variables.
    tys: Vars<Option<Ty>>,
    sets: Vars<SetVar>,
    /// How many of other bodies' variables this body's check solved: a checker bug (L2).
    foreign: u32,
    /// Reads of another body's variables, solved or not: what this body means then depends on
    /// that body's store, not its answer (`Cx::shallow`, `Cx::root`).
    foreign_reads: std::cell::Cell<u32>,
    /// The lambdas and set-passing calls this body made, written out as it closes.
    records: (Vec<LambdaId>, Vec<AddedId>),
    /// The members this body gave fns' and globals' sets: its own answer, which the program's
    /// `param_adds` and `global_adds` take as it closes (`settle_records`).
    adds: Adds,
    /// The impl search's answers this body asked for: index sites ask again and again.
    impl_memo: decls::ImplMemo,
    /// The `Indexed` read each receiver type takes, by the type and the count of domain rows
    /// then (rows are only added): every `s[i]` of one type asks the same.
    index_reads: std::cell::RefCell<HashMap<(Ty, usize), Option<decls::Member>>>,
}

/// The fns' sets and the globals' sets a body gave members, each with the member it gave.
type Adds = (
    HashMap<(FnId, usize), Vec<Member>>,
    HashMap<(usize, usize), Vec<Member>>,
);

impl Body {
    /// The type `type Z = Mod(p)` made, by its name `n` (R03.5.1).
    fn made_type(&self, syms: &Syms, n: &str) -> Option<Ty> {
        self.types.get(&self.syms.of(syms, n)?).cloned()
    }
    fn new(module: ModId) -> Body {
        let doms = HashMap::new();
        Body {
            tries: Vec::new(),
            assumed: Vec::new(),
            rhs_extent: None,
            frames: Vec::new(),
            tys: Vars::default(),
            sets: Vars::default(),
            foreign: 0,
            foreign_reads: std::cell::Cell::new(0),
            records: Default::default(),
            adds: (HashMap::new(), HashMap::new()),
            impl_memo: decls::ImplMemo::default(),
            index_reads: Default::default(),
            doms,
            types: HashMap::new(),
            block_doms: Vec::new(),
            owned: HashMap::new(),
            memo_clears: HashMap::new(),
            decl: None,
            konst: None,
            generics: Vec::new(),
            n_sets: 0,
            locals: Vec::new(),
            syms: BodySyms::default(),
            scopes: vec![HashMap::new()],
            top_depth: 1,
            self_local: None,
            made: None,
            obligations: Vec::new(),
            defaulted: Vec::new(),
            input_parts: Default::default(),
            let_ranges: Default::default(),
            ret: Ty::Unit,
            region: None,
            loops: 0,
            loop_frames: Vec::new(),
            framed: None,
            fields_at: None,
            allow_region: false,
            indexed_again: None,
            kept: None,
            recur: None,
            selves: Vec::new(),
            group: Vec::new(),
            ahead: Vec::new(),
            list_doms: Vec::new(),
            unsolved: Vec::new(),
            omitted: Vec::new(),
            rejects: Vec::new(),
            calls: Vec::new(),
            unmet_said: Default::default(),
            left_parts: Default::default(),
            refused_names: Default::default(),
            assigning: None,
            filter_is: None,
            is_only: Vec::new(),
            nested: None,
            joining: false,
            item: ItemId::file(
                cpl_next_ir::ids::FileId::new(crate::modules::PROGRAM),
                crate::modules::PROGRAM.into(),
            ),
            module,
        }
    }
}

/// One field a `with` line set, read as `ctx.field` in the rest of its block.
#[derive(Clone)]
struct CtxFrame {
    ctx: decls::ContextId,
    field: String,
    value: next::Expr,
}

/// The answers of other keys a check reads (structure.md change 1b).
#[derive(Clone, Copy)]
pub struct Answers<'a> {
    pub consts: &'a dyn Consts,
    pub keyed: &'a dyn Keyed,
}

/// The answers of other bodies a check reads by key (structure.md change 1b), so its answer
/// does not depend on which bodies were checked before it.
pub trait Keyed {
    /// The result the body of `-> _` fn `f` fixes (R02.9.3), checked alone, with no `_` left:
    /// `None` when it fixes none, `f` declares none to fix or `f` is in a cycle of such fns,
    /// whose calls read the result as declared.
    fn ret(&self, f: FnId) -> Option<Ty>;
    /// The row of the program's top-level value `t` as the whole top level's check leaves it
    /// (`global`): `None` for a check that works it out itself.
    fn global(&self, t: cpl_next_ir::ty::TopValueId) -> Option<Local>;
}

/// The values of constant expressions: the `const_value` query (`handbook/design/next/
/// incremental.md`). The driver works each out by running it on the engine, the one evaluator,
/// so the checker holds no evaluator of its own and does not depend on the engine.
pub trait Consts {
    /// The value of the expression at `at`, when nothing it reads is decided at run time:
    /// `None` for a value that is not a scalar.
    fn value(&self, at: cpl_next_ir::ids::SourceId) -> Result<Option<ops::Scalar>, ConstError>;
}

/// Why an expression has no value at compile time.
#[derive(Clone, Debug)]
pub enum ConstError {
    /// It reads something decided at run time.
    Open,
    /// It is asked for by a check run to work out a constant, before it has a value: the outer
    /// check that asked says whether it has one.
    Pending,
    /// Working it out trapped, ran past its step budget or read itself: the error, said where
    /// the expression is.
    Failed(Box<Msg>),
}

/// A check, one keyed item at a time: the program's top-level items in order (`top`), the
/// values a constant's run binds after them (`value`) and the fns whose bodies it checks
/// (`body`); `finish` checks what those reach and answers the whole.
/// A result's `_` that is no domain is fixed by its fn's body (R02.9.3): a call checked before
/// that body is checked again, with each such result as the bodies fixed it.
/// What bodies make is named as `prior` named it where they make it again: an edit leaves
/// the bodies it does not touch typed the same (`Ids::default()` for a first check).
pub struct Checker<'a> {
    cx: Cx<'a>,
    /// How many errors the declarations gave before any item.
    errs: usize,
    top: Vec<ItemId>,
    values: Vec<cpl_next_ir::ids::SourceId>,
    todo: Vec<FnId>,
    structs: Vec<StructId>,
    /// A tool build's root: its tool, the fn name it asks for, and that fn if the program has it.
    root: Option<entry::Rooted>,
}

/// The keyed views a check reads the declarations through.
pub struct Views<'a> {
    pub items: &'a dyn Items,
    pub names: &'a dyn views::Names,
    pub item_errors: &'a dyn views::ItemErrors,
    pub facts: &'a dyn views::FnFacts,
    pub rows: &'a dyn views::RoleRows,
    pub marks: &'a dyn views::MarkSearches,
    pub role_structs: &'a dyn views::RoleStructs,
    pub shapes: &'a dyn views::Shapes,
    pub methods: &'a dyn views::Methods,
    pub doms: &'a dyn views::DomFacts,
    pub tables: &'a dyn TypeTables,
    pub top: &'a dyn views::TopLevel,
    pub syms: &'a Syms,
    /// The program's module.
    pub program: ModId,
}

impl<'a> Checker<'a> {
    /// A check over `v`.
    pub fn new(
        v: Views<'a>,
        bodies: &'a dyn views::Bodies,
        answers: Answers<'a>,
        build: Build,
        prior: &Ids,
    ) -> Self {
        let Build {
            judge,
            checks,
            entry,
        } = build;
        let Views {
            items,
            names,
            item_errors,
            facts,
            rows,
            marks,
            role_structs,
            shapes,
            methods,
            doms,
            tables,
            top,
            syms,
            program,
        } = v;
        let top_values = top.top_values(program);
        let cx = Cx {
            values: answers.consts,
            keyed: answers.keyed,
            checks_kept: checks,
            checks,
            ctx_made: HashSet::new(),
            ctx_pending: Vec::new(),
            inst: None,
            per_instance: HashSet::new(),
            walk_errs: Vec::new(),
            growth: Vec::new(),
            inst_fns: Vec::new(),
            inst_done: Vec::new(),
            inst_stack: Vec::new(),
            items,
            names,
            item_errors,
            facts,
            bodies,
            rows,
            marks,
            role_structs,
            shapes,
            methods,
            doms,
            tables,
            syms,
            program,
            top_keys: (top_values.iter())
                .map(|t| (t.item.clone(), t.name, t.id))
                .collect(),
            dom_rows: Vec::new(),
            zonking: Default::default(),
            cyclic: Default::default(),
            early: Default::default(),
            view_keys: HashMap::new(),
            judge,
            errors: Vec::new(),
            lambdas: Default::default(),
            ids: prior.clone(),
            made: [0; 4],
            fn_at: u32::MAX,
            copy: 0,
            globals: (top_values.iter())
                .map(|t| (answers.keyed.global(t.id)).unwrap_or_else(|| top_global(syms, t)))
                .collect(),
            global_names: HashMap::new(),
            top_slots: (0..top_values.len()).collect(),
            param_adds: HashMap::new(),
            global_adds: HashMap::new(),
            added: Default::default(),
            domains: Domains::default(),
            fresh_eq: Vec::new(),
            as_body: Default::default(),
            none_lets: HashSet::new(),
            ranges: HashMap::new(),
            top_ranges: HashMap::new(),
            ret_busy: Vec::new(),
            fns: HashMap::new(),
            reached: Vec::new(),
            through_trait: Vec::new(),
            fanned_out: HashSet::new(),
            named: Default::default(),
            unnamed: HashMap::new(),
            held: HashMap::new(),
            consts: HashMap::new(),
            const_busy: HashSet::new(),
            b: Body::new(program),
        };
        let errs = cx.errors.len();
        Checker {
            cx,
            errs,
            top: Vec::new(),
            values: Vec::new(),
            todo: Vec::new(),
            structs: Vec::new(),
            root: match entry {
                Entry::Program => None,
                Entry::Test(name) => Some(entry::Rooted::new(Decorator::Test, name)),
                Entry::Interactor(name) => Some(entry::Rooted::new(Decorator::Interactor, name)),
            },
        }
    }

    /// Domain `k`, which decls declared: nameless until its statement or `fresh_dom` names it.
    pub fn declared_dom(&mut self, k: DomId) {
        let _ = &mut self.cx.domains[&k];
    }

    /// Domain `i`, a `domain C` a fn's result binds, shown as `name` (R02.9.3).
    pub fn fresh_dom(&mut self, i: DomId, name: &str) {
        let cx = &mut self.cx;
        // A result's `domain C` keeps its ends in one static slot per declaration site (R02.9.4).
        let slot = |cx: &mut Cx, role: &str| {
            cx.globals.push(Local {
                binds: None,
                name: role.to_string(),
                ty: Ty::Int,
                top: true,
                mutable: true,
                fixed: false,
                let_at: None,
                synthetic: true,
                temp: true,
            });
            VarRef::Global(cx.globals.len() - 1)
        };
        let (lo, len) = (slot(cx, "$lo"), slot(cx, "$len"));
        cx.domains[&i] = DomInfo {
            name: name.to_string(),
            len,
            lo,
            within: (None, None),
            owner: None,
            count: None,
            chars: false,
            counted: false,
            shown: Shown::Name,
        };
    }

    /// `@test` fn `id`, named at `at`: E0328 on it when it takes or returns something, and the
    /// fn a test build of its name calls (R06.4.17).
    pub fn test_fn(&mut self, id: FnId, at: cpl_next_ir::ids::SourceId) {
        self.tool_fn(Decorator::Test, id, at);
    }

    /// `@interactor` fn `id`, named at `at`: E0328 on it when it takes more than the solution
    /// or returns something, and the fn an interactor build of its name calls (R06.4.3).
    pub fn interactor_fn(&mut self, id: FnId, at: cpl_next_ir::ids::SourceId) {
        self.tool_fn(Decorator::Interactor, id, at);
    }

    fn tool_fn(&mut self, tool: Decorator, id: FnId, at: cpl_next_ir::ids::SourceId) {
        let cx = &mut self.cx;
        let items = cx.items;
        let f = items.f(id);
        let solution = cx.role_structs.role_struct(Role::Interactor);
        let wrong = entry::misshapen(tool, f, &at, solution, |t| cx.show(t));
        cx.errors.extend(wrong);
        if let Some(r @ entry::Rooted { found: None, .. }) = &mut self.root {
            let named = (cx.syms.get(&r.name)).and_then(|s| cx.names.fn_named(cx.program, s));
            if r.tool == tool && f.module == cx.program && named == Some(id) {
                r.found = Some((id, at));
            }
        }
    }

    /// An item decls found misdeclared at `at`, reported with the check's errors.
    pub fn misdeclared(
        &mut self,
        at: cpl_next_ir::ids::SourceId,
        code: cpl_diag::Code,
        msg: String,
    ) {
        (self.cx.errors).push(Msg::at(at, Msg::verdict(code, msg)));
        self.errs += 1;
    }

    /// Struct `s`'s field types, whose constant arguments `finish` checks.
    pub fn fields(&mut self, s: StructId) {
        self.structs.push(s);
    }

    /// Whether struct `s` holds another `s` inline through a field, so it has no size: an error
    /// at that field. Asked of each struct a loaded module declares, before any body is checked.
    pub fn sized(&mut self, s: StructId) {
        let cx = &mut self.cx;
        let items = cx.items;
        if let Some(f) = decls::field_holding_itself(items, s) {
            let s = items.s(s);
            cx.errors.push(Msg::at(
                s.field_at[f].clone(),
                Msg::verdict(
                    cpl_diag::codes::RECURSIVE_FIELD,
                    format!(
                        "a `{}` would hold another `{}` inline, so it has no size; \
             keep the others in a list and hold an index",
                        s.name, s.name
                    ),
                ),
            ));
            self.errs += 1;
        }
    }

    /// Top-level item `id`, in program order. A place binding holds the items below it, so the
    /// top level is checked once `finish` has them all.
    pub fn top(&mut self, id: ItemId) {
        self.top.push(id);
    }

    /// The expression at `at`, bound below the program's items by a top-level `let`: a
    /// `const`'s value under the const's name, so a later value reads it, any other held
    /// unnamed. A constant's run reads each from the globals they bind, in order.
    pub fn value(&mut self, at: cpl_next_ir::ids::SourceId) {
        self.values.push(at);
    }

    /// Fn `id`'s body. A made fn (a record's impls, a derived one) and one of an impl that is not
    /// live are checked once a reference reaches them.
    pub fn body(&mut self, id: FnId) {
        let items = self.cx.items;
        let f = items.f(id);
        if matches!(f.body, decls::Body::Synth(_)) {
            return;
        }
        let later = |i: decls::ImplId| {
            let s = matches!(items.imp(i).for_, Ty::Struct(s, ..) if items.s(s).record);
            !items.live(i) || s
        };
        if !matches!(f.owner, Some(Owner::Impl(i)) if later(i)) {
            self.todo.push(id);
        }
    }

    /// Keeps only the bodies `keep` asks for: a body answered alone (structure.md S1).
    pub fn retain_bodies(&mut self, keep: &dyn Fn(FnId) -> bool) {
        self.todo.retain(|f| keep(*f));
    }

    /// The result `f`'s body fixes, checked alone by a checker that checks nothing else
    /// (structure.md change 1b, `ret`).
    pub fn finish_ret(mut self, f: FnId) -> Option<Ty> {
        self.todo.clear();
        let tf = self.cx.nested(f, 0, None);
        unify::ground(&tf.ret).then_some(tf.ret)
    }
    /// Fn `g`'s own body checked alone, by a checker that checks nothing else (structure.md
    /// change 1b, `body`): `None` for one with no body to check.
    pub fn finish_body(mut self, g: FnId) -> Option<BodyAnswer> {
        self.todo.clear();
        let cx = &mut self.cx;
        let f = cx.items.f(g);
        let of_trait = matches!(f.owner, Some(Owner::Trait(_)));
        let lowered_intrinsic = f.intrinsic.is_some() && !of_trait;
        let undeclared = matches!(f.body, decls::Body::None) && !of_trait;
        if lowered_intrinsic || undeclared {
            return None;
        }
        let n = cx.errors.len();
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        let typed = cx.check_fn(g, Vec::new());
        Some(cx.answered(typed, n, &had))
    }
    /// The context copy `ask` checked alone, by a checker that checks nothing else.
    pub fn finish_copy(mut self, ask: &CopyAsk) -> BodyAnswer {
        self.todo.clear();
        let cx = &mut self.cx;
        let (n, had) = (cx.errors.len(), cx.lambdas.keys().copied().collect());
        cx.copy = ask.k;
        let mut typed = cx.check_fn(ask.id, ask.frames.clone());
        typed.ctx = ask.key.clone();
        cx.copy = 0;
        cx.answered(typed, n, &had)
    }
    /// Library const `c` checked alone, by a checker that checks nothing else (structure.md
    /// change 1b, `const_value`): the same answer whichever body reads it.
    pub fn finish_const(mut self, c: cpl_next_ir::ids::ItemNo) -> Option<ConstAnswer> {
        self.todo.clear();
        self.cx.library_const(decls::ConstId(c), Span::default())?;
        let (row, typed) = self.cx.consts.get(&c).cloned()?;
        let lambdas = self.cx.lambdas.clone();
        Some(ConstAnswer {
            row,
            typed,
            lambdas,
        })
    }

    /// The instance of `key` at `targs` (R08.2.13) checked alone, by a checker that checks
    /// nothing else (structure.md change 1b, `instance`). `chain` is the instances link reached
    /// it through, outermost first: one of the same fn at smaller type arguments is a growth,
    /// said along the chain.
    pub fn finish_instance(
        mut self,
        key: &BodyKey,
        targs: &[Ty],
        chain: &[(FnId, Vec<Ty>)],
    ) -> InstanceAnswer {
        self.todo.clear();
        let cx = &mut self.cx;
        let Some(g) = key.fn_id(cx.items) else {
            return InstanceAnswer::default();
        };
        let at = cx.items.f(g).item.at(Span::default());
        let had: HashSet<LambdaId> = cx.lambdas.keys().copied().collect();
        cx.inst_stack = chain.to_vec();
        let mut made = Vec::new();
        let copy = cx.check_instance(g, key.at_impl.clone(), targs, &at, Some(&mut made));
        let mut msgs = std::mem::take(&mut cx.errors);
        msgs.append(&mut cx.growth);
        let typed = made.pop().map(|(_, _, tf)| tf);
        let lambdas = instances::made_lambdas(cx, &had);
        InstanceAnswer {
            copy,
            typed,
            msgs,
            lambdas,
            copies: cx.asked_copies(),
        }
    }

    /// Checks the bodies the given items reach, and answers the whole.
    pub fn finish(self) -> Typed {
        self.finished().0
    }

    /// Each top-level value, the global it binds and that global's type, as the whole top level
    /// leaves them: what a body checked on its own reads for a top-level value (structure.md
    /// change 1b, `global`). A later statement can still fix a value's type (`var v = []` then
    /// `v.push(3)`), so this is the whole top level's answer, not a prefix's; no fn body is
    /// checked for it.
    pub fn finish_tops(mut self) -> Vec<(cpl_next_ir::ty::TopValueId, Local)> {
        self.todo.clear();
        let (typed, cx) = self.finished();
        (cx.top_keys.iter().zip(&cx.top_slots))
            .filter_map(|(k, &g)| Some((k.2, typed.globals.get(g)?.clone())))
            .collect()
    }

    fn finished(self) -> (Typed, Cx<'a>) {
        let Checker {
            mut cx,
            errs,
            top,
            values,
            todo,
            structs,
            root,
        } = self;
        let items = cx.items;
        let mut main_out = Vec::new();
        let mut cases: Option<(Option<TExpr>, Vec<TStmt>)> = None;
        // A `const` with a scalar value, and a domain whose ends have values, hoist; one read at
        // run time runs where it is written (R11.1.1).
        let main = statements(cx.bodies, &top);
        let lifted: Vec<Option<Option<ops::Scalar>>> = (main.iter())
            .map(|(off, s)| {
                cx.b.item = off.clone();
                cx.hoisted(s)
            })
            .collect();
        for ((off, s), known) in main.iter().zip(&lifted) {
            if let Some(known) = known {
                cx.b.item = off.clone();
                main_out.push(TStmt::Item(off.clone()));
                cx.top_item(s, *known, &mut main_out);
                cx.top_ranges_after(off, &mut main_out);
            }
        }
        // A bare `with` line comes before the program's first statement (R09.1.1).
        let mut begun = false;
        // The domains declared from here on are a test case's own.
        let mut case_doms = 0;
        // Statements a `let p = mut a[i]` above holds ran inside its lend.
        let mut placed = 0;
        // The lines a tool build leaves out, whose globals no `let` fills.
        let mut left_out = HashSet::new();
        for (k, ((off, s), hoisted)) in main.iter().zip(&lifted).enumerate() {
            if hoisted.is_none() && placed > 0 {
                placed -= 1;
                continue;
            }
            cx.b.item = off.clone();
            let span = cx.at(s);
            // `@!multitest`: the count is read once and everything below runs once per case.
            let counted = s.directive().filter(multitest);
            // A test ignores the divider: what is below it runs once, with the rest (R06.4.17).
            // The judge's side runs once per case in cpl (R06.4.3); cpl-next does not build that.
            if let (Some(Decorator::Interactor), Some(_)) =
                (root.as_ref().map(|r| r.tool), &counted)
            {
                let name = Decorator::Multitest.name().to_string();
                cx.err(span, Unbuilt::Decorator { name });
            }
            if let (None, Some(m), None) = (&cases, &counted, &root) {
                case_doms = cx.b.block_doms.len();
                main_out.push(TStmt::Item(off.clone()));
                let reads = case_count(m).unwrap_or_else(|| {
                    cx.err(span, Unbuilt::MultitestArg);
                    true
                });
                let count = reads.then_some(TExpr {
                    kind: TK::ReadInt,
                    ty: Ty::Int,
                    span,
                });
                cases = Some((count, Vec::new()));
            }
            let memo_item = matches!(s.decl(), Some(next::Decl::Fn(fd)) if stmt::is_memo(&fd));
            let unbuilt: Vec<String> = (s.directive().filter(|x| !multitest(x)))
                .and_then(|x| x.name())
                .into_iter()
                .chain(s.decorators().iter().filter_map(next::Decorator::name))
                .filter(|n| !(memo_item && n.text() == "memo"))
                .map(|t| t.text().to_string())
                .collect();
            for name in unbuilt {
                cx.err(span, Unbuilt::Decorator { name });
            }
            // A hoisted item ran above; `@!multitest` on it still divides the file here.
            if hoisted.is_some() {
                continue;
            }
            // A test runs the file's declarations, an interactor its `const` and `impl` lines, and
            // neither any other line (R06.4.17, R06.4.3).
            let runs = |r: &entry::Rooted| match r.tool {
                Decorator::Interactor => s.judge_runs(),
                _ => s.declares(),
            };
            if root.as_ref().is_some_and(|r| !runs(r)) {
                left_out.insert(off.clone());
                continue;
            }
            let into = match &mut cases {
                Some((_, body)) => body,
                None => &mut main_out,
            };
            let bare_with = matches!(s.stmt(), Some(next::Stmt::With(w)) if w.body().is_none());
            if bare_with && begun {
                let code = cpl_diag::codes::WITH_NOT_FIRST;
                cx.err(
                    span,
                    Msg::verdict(code, "a bare `with` line comes first in its block"),
                );
                continue;
            }
            begun |= !bare_with;
            if let Some(st) = s.stmt() {
                cx.leaves_from_parts(st.syntax());
            }
            into.push(TStmt::Item(off.clone()));
            if let Some((p, _)) = s.stmt().as_ref().and_then(place::place_binding) {
                let items: Vec<(ItemId, next::Item)> = (main[k..].iter().zip(&lifted[k..]))
                    .filter(|(_, l)| l.is_none())
                    .map(|(x, _)| x.clone())
                    .collect();
                let rest: Vec<next::Item> = items[1..].iter().map(|(_, s)| s.clone()).collect();
                let held = place::place_held(&p, &rest);
                placed = held;
                into.pop();
                cx.items_placed(&items[..=held], into);
                continue;
            }
            cx.top_item(s, None, into);
            cx.top_ranges_after(off, into);
            if let Some(i) = cx.early.take() {
                let name = (cx.doms.top_dom_name(&i)).map_or("", |n| items.text(n));
                cx.err(
                    span,
                    Msg::verdict(
                        cpl_diag::codes::USED_BEFORE_SET,
                        format!(
                            "domain `{name}` is used above the line that declares it (R11.1.1)"
                        ),
                    ),
                );
            }
        }
        // Each value a constant's run works out is a top-level `let` after the program's items.
        for at in &values {
            let item = cx.bodies.item(&at.item);
            let e = (item.iter().flat_map(|i| i.syntax().descendants()))
                .filter_map(next::Expr::cast)
                .find(|e| e.syntax().span() == at.span);
            let (Some(item), Some(e)) = (item, e) else {
                let what = "a constant's expression is not in its item";
                cx.errors.push(Msg::at(at.clone(), Msg::internal(what)));
                continue;
            };
            cx.b.item = at.item.clone();
            main_out.push(TStmt::Item(at.item.clone()));
            let span = cx.at(&e);
            let name = const_name(&item, &e);
            let var = cx.let_name(name.as_deref().unwrap_or(HELD), &e, span, &mut main_out);
            if let (None, VarRef::Global(g)) = (&name, var) {
                cx.globals[g].temp = true;
            }
        }
        if let Some(r) = &root {
            entry::call_root(&mut cx, r, &mut main_out);
        }
        let mut calls = cx.top_calls(&main_out);
        if let Some((_, body)) = &cases {
            calls.extend(cx.top_calls(body));
        }
        cx.close_body(calls);
        for text in cx.foreign_text("the top level") {
            cx.errors.push(Msg::internal(text));
        }
        if let Some((count, body)) = cases {
            let doms: Vec<(DomId, String)> = (cx.b.block_doms[case_doms..].iter())
                .map(|k| (k.clone(), cx.domains[&k].name.clone()))
                .collect();
            let above: Vec<(VarRef, String, Ty)> = (main_out.iter())
                .filter_map(|s| match s {
                    TStmt::Let(VarRef::Global(g), _) => Some(*g),
                    _ => None,
                })
                .map(|g| {
                    (
                        VarRef::Global(g),
                        cx.globals[g].name.clone(),
                        cx.zonk(&cx.globals[g].ty),
                    )
                })
                .collect();
            for leak in cases::per_test_leaks(&above, &doms, &body) {
                let cases::Leak {
                    item,
                    span,
                    name,
                    dom,
                } = leak;
                let text = format!(
                "`{name}` is declared above `@!multitest`, so a `{dom}` stored in it would outlive its test case"
            );
                let msg = Msg::verdict(cpl_diag::codes::FRESH_TYPE_LEAKS_TEST, text);
                let help =
                    format!("declare `{name}` below `@!multitest`, so each test case has its own");
                let outer = std::mem::replace(&mut cx.b.item, item);
                cx.err_help(span, msg, Some(help));
                cx.b.item = outer;
            }
            main_out.push(TStmt::Cases(count, body));
        }
        cx.own_global_sets();
        cx.settle_records();
        cx.settle_globals();
        let mut todo = todo;
        // In the order the collector made them, so a program over std checks as one collection would.
        todo.sort_by_key(|id| std::cmp::Reverse((items.f(*id).made, items.fn_place(*id))));
        cx.name_types(&main_out);
        let mut deferred: HashMap<FnId, Vec<Msg>> = HashMap::new();
        let mut quiet_fns = HashSet::new();
        let mut ctx_fns: Vec<(u64, FnId, TypedFn)> = Vec::new();
        loop {
            ctx_fns.append(&mut cx.inst_fns);
            loop {
                let fresh = std::mem::take(&mut cx.named.get_mut().1);
                if fresh.is_empty() {
                    break;
                }
                for (m, quiet) in fresh.iter().flat_map(|s| cx.unnamed.remove(s)).flatten() {
                    match quiet {
                        true => cx.through_trait.push(m),
                        false => cx.reached.push(m),
                    }
                }
                let named = cx.named.get_mut();
                for s in fresh.iter().flat_map(|s| cx.held.remove(s)).flatten() {
                    if named.0.insert(s) {
                        named.1.push(s);
                    }
                }
            }
            todo.append(&mut cx.reached);
            if let Some((id, k, frames, key)) = cx.ctx_pending.pop() {
                cx.copy = k;
                let mut tf = cx.check_fn(id, frames);
                tf.ctx = key;
                cx.copy = 0;
                ctx_fns.push((k, id, tf));
                continue;
            }
            let (id, quiet) = match todo.pop() {
                Some(id) => (id, false),
                None => match cx.through_trait.pop() {
                    Some(id) => (id, true),
                    None => break,
                },
            };
            let f = items.f(id);
            // A trait's fn whose body is an intrinsic is checked into that operation on `Self`.
            let of_trait = matches!(f.owner, Some(Owner::Trait(_)));
            let lowered_intrinsic = f.intrinsic.is_some() && !of_trait;
            let undeclared = matches!(f.body, decls::Body::None) && !of_trait;
            if cx.fns.contains_key(&id) || lowered_intrinsic || undeclared {
                continue;
            }
            if !quiet {
                let tf = cx.check_fn(id, Vec::new());
                cx.fns.insert(id, tf);
                continue;
            }
            quiet_fns.insert(id);
            let n = cx.errors.len();
            cx.reach(id);
            let named_before = cx.named.get_mut().1.len();
            let tf = cx.check_fn(id, Vec::new());
            cx.hold_names(id, named_before);
            cx.fns.insert(id, tf);
            let errors = cx.errors.split_off(n);
            let more = std::mem::take(&mut cx.reached);
            cx.through_trait.extend(more);
            if !errors.is_empty() {
                deferred.insert(id, errors);
            }
        }
        // Every top value's global is filled by its `let` when that `let` ran here (a constant's
        // run leaves out the program's `let`s); one left unfilled with no refusal to explain it
        // is a checker ordering bug, reported rather than read as `Error`.
        if cx.errors.is_empty() {
            for ((item, name, _), &g) in cx.top_keys.iter().zip(&cx.top_slots) {
                if top.contains(item) && !left_out.contains(item) && cx.globals[g].ty == Ty::Error {
                    let what = format!(
                        "`{}`'s global was never filled by its `let`",
                        items.text(*name)
                    );
                    cx.errors
                        .push(Msg::at(item.at(Span::default()), Msg::internal(what)));
                }
            }
        }
        let call_live = cx.adds_live();
        let mut call_adds: Vec<_> = std::mem::take(&mut cx.added).into_iter().collect();
        call_adds.sort_by(|a, b| a.0.cmp_in(&b.0, items));
        // Zonk: every variable is replaced by what it was solved to.
        let mut main_z = main_out;
        for s in &mut main_z {
            if let TStmt::Item(off) = s {
                cx.b.item = off.clone();
            }
            cx.zonk_stmt(s);
        }
        cx.unfixed_targs(errs);
        cx.rejected_defaults();
        let top_calls = std::mem::take(&mut cx.b.calls);
        for (caller, m) in Cx::inherited_rejects(&mut cx.fns, &ctx_fns, &top_calls) {
            match caller.filter(|g| quiet_fns.contains(g)) {
                Some(g) => deferred.entry(g).or_default().push(m),
                None => cx.errors.push(m),
            }
        }
        // Each call one `_`-result fn's body makes of another: caller, site, callee (R02.9.7).
        let holes = |g: &FnId| cx.facts.ret_hole(*g);
        let mut ids: Vec<FnId> = cx.fns.keys().copied().collect();
        ids.sort_by_key(|g| cpl_next_ir::ids::Numbered::no(*g).0);
        let bodies =
            (ids.iter().map(|g| (*g, &cx.fns[g]))).chain(ctx_fns.iter().map(|c| (c.1, &c.2)));
        let ret_calls: Vec<(FnId, cpl_next_ir::ids::SourceId, FnId)> = (bodies
            .filter(|(g, _)| holes(g)))
        .flat_map(|(g, tf)| (tf.calls.iter()).map(move |(at, f, _)| (g, at.clone(), *f)))
        .filter(|(_, _, f)| holes(f))
        .collect();
        for members in unify::ret_cycles(&ret_calls, |f| items.f(f).span.clone()) {
            let inside = |f: &FnId| members.contains(f);
            let Some(at) = (ret_calls.iter())
                .filter(|(g, _, f)| inside(g) && inside(f))
                .map(|c| c.1.clone())
                .min()
            else {
                continue;
            };
            let name = |m: &FnId| format!("`{}`", items.f(*m).name);
            let text = match &members[..] {
                [one] => cpl_diag::msgs::check::RET_HOLE_CALLS_ITSELF.say(&[&items.f(*one).name]),
                [rest @ .., last] => {
                    let rest: Vec<String> = rest.iter().map(name).collect();
                    let named = format!("{} and {}", rest.join(", "), name(last));
                    cpl_diag::msgs::check::RET_HOLE_CALL_EACH_OTHER.say(&[&named])
                }
                [] => continue,
            };
            let mut msg = Msg::at(at, Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, text));
            msg.help = Some(cpl_diag::msgs::check::RET_HOLE_HELP.say(&[]));
            cx.errors.push(msg);
        }
        ctx_fns.sort_by_key(|c| c.0);
        let mut globals = cx.globals.clone();
        for g in &mut globals {
            g.ty = cx.zonk(&g.ty);
        }
        let lambdas = cx.lambdas.clone();
        let call_adds = (call_adds.into_iter())
            .zip(call_live)
            .filter_map(|(call, live)| live.then_some(call))
            .collect();
        // Each written out by the body that gave it members (`settle_records`).
        let param_adds = (cx.param_adds.clone().into_iter())
            .map(|(k, ms)| (k, SetTy::Closed(ms)))
            .collect();
        let global_adds = (cx.global_adds.clone().into_iter())
            .map(|(k, ms)| (k, SetTy::Closed(ms)))
            .collect();
        cx.growing_instantiation();
        if !(cx.errors.iter()).any(|m| m.code == cpl_diag::codes::GROWING_INSTANTIATION) {
            cx.errors.append(&mut cx.growth);
        }
        if cx.domains.iter().any(|(_, d)| d.name.is_empty()) {
            cx.errors.push(Unbuilt::UndeclaredTopDomain.into());
        }
        if cx.cyclic.get() {
            cx.errors.push(Msg::internal("a variable holding a function is assigned a function built from its own old value, so the set of functions it can hold contains itself; bind the new function to a new name"));
        }
        for s in structs {
            for (_, t) in &items.s(s).fields {
                unify::const_errors(cx.values, t, &mut cx.errors);
            }
        }
        let per_instance = (cx.per_instance.iter())
            .map(|f| cx.body_key(*f, None).fn_)
            .collect();
        for (k, &g) in cx.top_keys.iter().zip(&cx.top_slots) {
            if let Some(l) = globals.get_mut(g) {
                l.binds = Some(k.2);
            }
        }
        let typed = Typed {
            checks: cx.checks,
            domains: cx.domains.clone(),
            dom_rows: cx.dom_rows.clone(),
            fns: cx.fns.clone(),
            ctx_fns,
            globals,
            consts: {
                let mut c: Vec<_> = (cx.consts.iter())
                    .map(|(k, (r, f))| (*k, r.clone(), f.clone()))
                    .collect();
                c.sort_by_key(|x| x.0);
                c
            },
            main: main_z,
            lambdas,
            param_adds,
            global_adds,
            call_adds,
            errors: cx.errors.clone(),
            deferred,
            quiet: quiet_fns,
            ids: cx.ids.clone(),
            per_instance,
        };
        (typed, cx)
    }
}

impl<'a> Cx<'a> {
    /// What an expression that was diagnosed or refused becomes. An operation on it is the
    /// error node again and says nothing more, so one fault is one diagnostic.
    fn error_node(span: Span) -> TExpr {
        TExpr {
            kind: TK::Error,
            ty: Ty::Error,
            span,
        }
    }
    fn is_error(&self, t: &Ty) -> bool {
        self.shallow(t) == Ty::Error
    }
    fn err(&mut self, span: Span, msg: impl Into<Msg>) {
        self.err_help(span, msg, None);
    }
    fn err_help(&mut self, span: Span, msg: impl Into<Msg>, help: Option<String>) {
        self.err_help_at(self.b.item.at(span), msg, help);
    }
    fn err_help_at(
        &mut self,
        at: cpl_next_ir::ids::SourceId,
        msg: impl Into<Msg>,
        help: Option<String>,
    ) {
        let mut msg = Msg::at(at, msg);
        if help.is_some() {
            msg.help = help;
        }
        self.errors.push(msg);
    }
    /// The source text `span` covers.
    fn text(&self, span: Span) -> &'a str {
        self.bodies.text(&self.b.item.at(span))
    }
    /// A reference reached fn `id`: it is checked, and what its library declaration uses that
    /// the slice does not build is said once. A trait's method reaches every impl's.
    /// Which copy of `id` a call here makes: 0 when no context it `uses` is set around the
    /// call, else the one checked under the values set (R09.1.3, R09.1.4).
    /// The copy a call of trait `tr`'s fn `method` makes.
    pub(crate) fn trait_ctx(&mut self, tr: TraitId, method: &str) -> u64 {
        match self.method_in(&self.items.t(tr).methods, method) {
            Some(m) => self.ctx_copy(m),
            None => 0,
        }
    }
    /// The impl lookup: decls' impls and the rows of the domains this check declares.
    pub(crate) fn impls(&self) -> Impls<'_> {
        Impls {
            items: self.items,
            rows: &self.dom_rows,
            memo: Some(&self.b.impl_memo),
        }
    }
    /// `f`'s body, checked for the impl written at `at_impl` when that impl does not write it.
    pub(crate) fn body_key(&self, f: FnId, at_impl: Option<cpl_next_ir::ids::SourceId>) -> BodyKey {
        BodyKey {
            at_impl,
            ..body_key(self.items.f(f))
        }
    }
    /// A trait's fn's copy has each impl's checked under the same values; lower pairs them.
    pub(crate) fn ctx_copy(&mut self, id: FnId) -> u64 {
        let around: Vec<CtxFrame> = self.b.frames.iter().rev().cloned().collect();
        let k = self.copy_under(id, &around);
        let f = self.items.f(id);
        if let (Some(Owner::Trait(t)), true) = (f.owner, k != 0) {
            for im in live_impls(self.items, t) {
                if let Some(m) = self.method_in(&im.methods, &f.name) {
                    self.copy_under(m, &around);
                }
            }
        }
        k
    }
    /// The copy of `id` checked under the innermost of `around` that it `uses`, or 0 for none.
    fn copy_under(&mut self, id: FnId, around: &[CtxFrame]) -> u64 {
        let f = self.items.f(id);
        let used: Vec<decls::ContextId> = (f.uses.iter())
            .filter_map(|n| match self.named(f.module, n) {
                Some(decls::Named::Context(c)) => Some(c),
                _ => None,
            })
            .collect();
        let mut seen = HashSet::new();
        let mut frames: Vec<CtxFrame> = (around.iter())
            .filter(|x| used.contains(&x.ctx) && seen.insert((x.ctx, x.field.clone())))
            .cloned()
            .collect();
        if frames.is_empty() {
            return 0;
        }
        frames.sort_by(|a, b| {
            (self.items.context_place(a.ctx), &a.field)
                .cmp(&(self.items.context_place(b.ctx), &b.field))
        });
        let mut key = self.body_key(id, None);
        key.frames = (frames.iter())
            .map(|x| {
                let c = self.items.context_key(x.ctx).clone();
                (c, x.field.clone(), top::konst(&x.value))
            })
            .collect();
        key.frames.sort();
        let k = copy_of(&key, None);
        if self.ctx_made.insert(k) {
            self.ctx_pending.push((id, k, frames, key.frames));
        }
        k
    }

    /// A call reaches a fn that adds closures to a set argument, so the set it passes gains
    /// them: a set the caller owns takes them as a member, and a set parameter of the caller
    /// passes them on to its own callers. Run to a fixpoint once every body is checked.
    /// Which calls' callees may add to the set they are passed there, read from the summaries
    /// alone (`param_adds`): no body is checked again.
    fn adds_live(&self) -> Vec<bool> {
        // Each call, in `added`'s order: `None` if its callee always may add, else the calls
        // whose liveness makes it live.
        let mut keys: Vec<AddedId> = self.added.keys().copied().collect();
        cpl_next_ir::order::sort_in(&mut keys, self.items);
        let deps: Vec<Option<Vec<usize>>> = (keys.iter().map(|k| &self.added[k]))
            .map(|(f, slot)| {
                let fd = self.items.f(f.decl);
                if matches!(fd.owner, Some(Owner::Trait(_))) && *slot >= fd.n_sets {
                    return None;
                }
                let mut on = Vec::new();
                for m in self.param_adds.get(&(f.decl, *slot)).into_iter().flatten() {
                    match m {
                        Member::Sub(SetTy::AddedAt(c)) => {
                            on.extend(keys.binary_search_by(|k| k.cmp_in(c, self.items)).ok())
                        }
                        _ => return None,
                    }
                }
                Some(on)
            })
            .collect();
        let mut live = vec![false; keys.len()];
        loop {
            let next: Vec<bool> = (deps.iter())
                .map(|d| d.as_ref().is_none_or(|d| d.iter().any(|&i| live[i])))
                .collect();
            if next == live {
                return live;
            }
            live = next;
        }
    }
    pub(crate) fn reach(&mut self, id: FnId) {
        let (d, names) = (self.items, self.names);
        let f = d.f(id);
        self.reached.push(id);
        if let Some(Owner::Trait(t)) = f.owner.filter(|_| self.fanned_out.insert(id)) {
            for im in live_impls(d, t) {
                if let Some(m) = self.method_in(&im.methods, &f.name) {
                    let made = matches!(im.for_, Ty::Struct(s, ..) if d.s(s).record);
                    let quiet = !names.of_program(im.module) || made;
                    match im.for_ {
                        Ty::Struct(s, ..)
                            if matches!(d.f(m).body, decls::Body::Synth(_))
                                && !self.named.borrow().0.contains(&s) =>
                        {
                            self.unnamed.entry(s).or_default().push((m, quiet))
                        }
                        _ if quiet => self.through_trait.push(m),
                        _ => self.reached.push(m),
                    }
                }
            }
        }
        let module = names.module_name(f.module);
        let errors = self.item_errors;
        let mut said = errors.fn_errors(id).to_vec();
        if let Some(Owner::Struct(s)) = f.owner {
            said.extend(errors.struct_errors(s).iter().cloned());
        }
        let tr = match f.owner {
            Some(Owner::Trait(t)) => Some(t),
            Some(Owner::Impl(i)) => Some(d.imp(i).trait_.tr),
            _ => None,
        };
        if let Some(t) = tr {
            said.extend(errors.trait_errors(t).iter().cloned());
        }
        said.extend(errors.module_errors(f.module).iter().cloned());
        // An item's errors are said once among the errors still said: a body whose errors are
        // put aside (a quiet body, an instance's copy) takes them only if no one said them.
        for e in said.into_iter().map(|e| e.in_module(module)) {
            if !self.errors.contains(&e) {
                self.errors.push(e);
            }
        }
    }
    /// E0409: a fn that gives a value gives one, or leaves, on every path through its body;
    /// `end` is where its body can end without one. Whether it was reported.
    pub(crate) fn falls_through(&mut self, name: &str, end: fall_through::End, ret: &Ty) -> bool {
        let Some((at, how)) = end else {
            return false;
        };
        if matches!(self.shallow(ret), Ty::Unit | Ty::Error) {
            return false;
        }
        let value = cpl_diag::with_article(&self.show(ret));
        let text =
            cpl_diag::msgs::check::FN_FALLS_THROUGH_AND_THEN_ENDS_WITHOUT.say(&[&how, &name]);
        let help = fall_through::help(name, &value, how);
        let msg = Msg::verdict(cpl_diag::codes::FN_FALLS_THROUGH, text);
        self.err_help(at, msg, Some(help));
        true
    }

    /// Holds the types quiet fn `id`'s body named after the first `before` until the type
    /// `id` is a member of is named, when that is a struct not named yet.
    fn hold_names(&mut self, id: FnId, before: usize) {
        let d = self.items;
        let of = match d.f(id).owner {
            Some(Owner::Struct(s)) => Some(s),
            Some(Owner::Impl(k)) => match d.imp(k).for_ {
                Ty::Struct(s, ..) => Some(s),
                _ => None,
            },
            _ => None,
        };
        let named = self.named.get_mut();
        // Named before this body was, not by it: its own `self` names it.
        let live = |s: &StructId| named.0.contains(s) && !named.1[before..].contains(s);
        let Some(of) = of.filter(|s| !live(s)) else {
            return;
        };
        let new = named.1.split_off(before);
        for s in &new {
            named.0.remove(s);
        }
        self.held.entry(of).or_default().extend(new);
    }
    /// Marks the types `stmts` name, a tree zonked once it is whole, as named. Only the naming
    /// is kept: the calls this zonk records are recorded again by the tree's own zonk.
    fn name_types(&mut self, stmts: &[TStmt]) {
        let (calls, unsolved) = (self.b.calls.len(), self.b.unsolved.len());
        for mut s in stmts.iter().cloned() {
            self.zonk_stmt(&mut s);
        }
        self.b.calls.truncate(calls);
        self.b.unsolved.truncate(unsolved);
    }
    /// `tf` with every variable replaced by what it was solved to.
    /// A domain returned as the result's fresh `C` is `C` in the body (R02.9.3), so the body's
    /// types name it once, as the body domain, whose ends it reads; the result stays `C`.
    fn zonk_fn(&mut self, tf: &mut TypedFn) {
        tf.ret = self.zonk(&tf.ret);
        let ret = &tf.ret;
        let doms = (self.fresh_eq.iter())
            .filter(|(_, c)| pattern::holds_dom(ret, c))
            .map(|(j, c)| (c.clone(), j.clone()))
            .collect();
        *self.as_body.borrow_mut() = AsBody { doms };
        self.zonk_expr(&mut tf.body);
        for l in &mut tf.locals {
            l.ty = self.zonk(&l.ty);
        }
        tf.region = (tf.region.take()).map(|(l, t)| (l, self.zonk(&t)));
        self.as_body.take();
    }
    /// Settles what the body at hand left open, in its own check: the struct defaults its calls
    /// leave, then the `Int` of omitted defaults (R08.2.5, R08.2.11). A body that left them would
    /// have the next body checked settle them.
    /// `calls` are the body's calls: an instance one needs to fix its types is checked here.
    /// Before what the body's calls need is solved, and again once its defaults are settled.
    fn close_body(&mut self, calls: Vec<(instances::Edge, cpl_next_ir::ids::SourceId)>) {
        self.demand_open(calls.clone());
        self.solve(false);
        for (s, targs) in std::mem::take(&mut self.b.defaulted) {
            self.settle_defaults(s, &targs);
        }
        self.demand_open(calls);
        self.solve(true);
    }
    /// What a body's check that solved other bodies' variables reports, once it is over.
    fn foreign_text(&mut self, whose: &str) -> Vec<String> {
        let n = std::mem::take(&mut self.b.foreign);
        let r = self.b.foreign_reads.replace(0);
        let solved = format!("{whose}'s check solved {n} variables of another body's check");
        let read = format!("{whose}'s check read another body's variables {r} times");
        [(n > 0).then_some(solved), (r > 0).then_some(read)]
            .into_iter()
            .flatten()
            .collect()
    }
    fn check_fn(&mut self, id: FnId, frames: Vec<CtxFrame>) -> TypedFn {
        let outer = self.b.open();
        // An instance copy solves its own variables for what its caller left open, and the
        // caller takes the answer (`check_instance`): each body stays its own store.
        let mut inst = self.inst.take();
        for t in inst.iter_mut().flatten() {
            *t = self.fresh_open(t);
        }
        self.inst = inst;
        let errs = self.errors.len();
        let calls0 = self.b.calls.len();
        let lends_last = |b: &next::Block| matches!(b.stmts().last(), Some(next::Stmt::Lend(_)));
        let d = self.items;
        let f = d.f(id);
        self.b.decl = Some(id);
        // A body checked on demand from the top level leaves the top level's own count as it was.
        let top_made = std::mem::take(&mut self.made);
        self.fn_at =
            (d.fns_of(&f.item).iter().position(|&g| g == id)).map_or(u32::MAX, |k| k as u32);
        self.b.module = f.module;
        let top_doms = self.b.doms.clone();
        let top_owned = self.b.owned.clone();
        let top_clears = self.b.memo_clears.clone();
        self.b.generics = f.generics.clone();
        // A fn's result slots are set parameters after its own: each call passes its sets.
        self.b.n_sets = f.n_sets + f.n_ret_sets;
        self.b.locals = Vec::new();
        // What a local was known to hold belongs to the body that bound it (R02.10.2).
        (self.b.let_ranges).retain(|v, _| matches!(v, VarRef::Global(_)));
        // A body names a top-level `let` by key: its known range carries over under that key.
        for (k, &g) in self.top_keys.iter().zip(&self.top_slots) {
            if let Some(&r) = self.b.let_ranges.get(&VarRef::Global(g)) {
                let t = VarRef::Named(cpl_next_ir::whole::Named::Top(k.2));
                self.b.let_ranges.insert(t, r);
            }
        }
        self.b.syms = BodySyms::default();
        self.b.scopes = vec![HashMap::new()];
        self.b.item = f.item.clone();
        self.b.self_local = None;
        // A top-level fn reads the contexts it was written in, and a `uses` fn its caller's
        // (R09.1.3): `frames` are the values this copy of it is checked under.
        let frames = std::mem::replace(&mut self.b.frames, frames);
        if let Some(ty) = f.self_ty.clone().filter(|_| f.self_mode != SelfMode::None) {
            self.b.self_local = Some(self.add_local(&f.self_name, ty));
        }
        let mut params = Vec::new();
        for t in (f.params.iter().map(|p| &p.ty)).chain([&f.ret]) {
            unify::const_errors(self.values, t, &mut self.errors);
        }
        let assumed = self.assumed_defaults(f);
        let assume = |t: &Ty| match &assumed {
            Some(tys) => Subst { tys, sets: &[] }.ty(t),
            None => t.clone(),
        };
        for p in &f.params {
            let ty = self.fresh_sets(&assume(&p.ty));
            let l = self.add_local(&p.name, ty);
            // A `_` parameter: decls gives it no name.
            self.b.locals[l].temp = p.name.is_empty();
            params.push(l);
        }
        let n = f.n_sets;
        self.b.region =
            (f.region.clone()).map(|(l, t)| (l, map_slots(&t, &|k| SetTy::Param(n + k))));
        let ret = self.found_ret(id).unwrap_or_else(|| assume(&d.f(id).ret));
        let holes = self.facts.ret_hole(id) && !unify::ground(&ret);
        let ret = if holes { self.open_holes(&ret) } else { ret };
        self.b.ret = map_slots(&ret, &|k| SetTy::Param(n + k));
        let ret = self.b.ret.clone();
        // A fn refused as declared (a decorator the slice lacks) is that refusal, and one rejected
        // as declared is that error: its body is not checked.
        let refused = self.facts.refused(id) || self.facts.body_rejected(id);
        // A body that can end without its value is that error, not a mismatch at its end.
        let syntax = match f.body {
            decls::Body::Written | decls::Body::Value => {
                (self.bodies.item(&f.item)).and_then(|it| decls::body_of(d, id, &it))
            }
            decls::Body::Synth(_) | decls::Body::None => None,
        };
        match &syntax {
            Some(next::FnBody::Block(b)) => self.leaves_from_parts(b.syntax()),
            Some(next::FnBody::Expr(e)) => self.leaves_from_parts(e.syntax()),
            None => {}
        }
        let end = (syntax.as_ref()).and_then(|b| b.falls_through(&|n| self.traps(n)));
        let falls = !refused
            && f.region.is_none()
            && f.intrinsic.is_none()
            && self.falls_through(&f.name, end, &ret);
        let body = match &syntax {
            _ if refused => Self::error_node(Span::new(0, 0)),
            Some(next::FnBody::Block(b)) if falls => self.block(b, Some(&Ty::Unit)),
            Some(next::FnBody::Expr(e)) if falls => self.tail_block(&[], Some(e), Some(&Ty::Unit)),
            // A trait's fn whose body is an operation on `Self`, as `Domain`'s are.
            _ if f.intrinsic.is_some() => {
                let span = Span::new(0, 0);
                let arg = match self.b.self_local {
                    Some(l) => Some((l, Ty::Param(0))),
                    None => params.first().map(|&l| (l, Ty::Int)),
                };
                let arg = arg.map(|(l, ty)| TExpr {
                    kind: TK::Var(VarRef::Local(l)),
                    ty,
                    span,
                });
                let op = f.intrinsic.map_or("", |i| i.id());
                let made = match f.intrinsic {
                    Some(cpl_next_ir::ops::Intrinsic::Domain(dop)) => {
                        self.domain_op(Ty::Param(0), dop, arg, span)
                    }
                    _ => None,
                };
                made.unwrap_or_else(|| {
                    self.err(span, Unbuilt::TraitIntrinsic { op: op.to_string() });
                    TExpr {
                        kind: TK::Error,
                        ty: Ty::Error,
                        span,
                    }
                })
            }
            // A block that reaches its end with no value gives `()`, not the result; a
            // generator's or lender's result is what it yields or lends.
            Some(next::FnBody::Block(b)) => match self.block(b, Some(&ret)) {
                v @ TExpr {
                    kind: TK::Block(_, None),
                    ..
                } if f.region.is_none() && !b.never_ends(&|n| self.traps(n)) && !lends_last(b) => {
                    self.coerce(v, &ret)
                }
                v => v,
            },
            // A generator's one expression is the sequence it yields, or, when it yields itself
            // (`= match k: 0: yield 1 ...`), its body (R07.2.10).
            Some(next::FnBody::Expr(e)) if matches!(f.region, Some((false, _))) => {
                if yields_in(e) {
                    self.tail_block(&[], Some(e), Some(&ret))
                } else {
                    let span = self.at(e);
                    self.scoped_block(span, |cx, out| {
                        cx.yield_all(e, span, out);
                        None
                    })
                }
            }
            // An expression that never gives a value is the body, not its result (R01.6.7).
            Some(next::FnBody::Expr(e)) if e.leaves(&|n| self.traps(n)) => {
                self.tail_block(&[], Some(e), Some(&ret))
            }
            // A `lends mut` fn's one expression is the place it lends (R05.6.3).
            Some(next::FnBody::Expr(e)) if matches!(f.region, Some((true, _))) => {
                let span = self.at(e);
                self.scoped_block(span, |cx, out| {
                    cx.lend_stmt(e, span, out);
                    None
                })
            }
            // A `()` fn's one expression is a statement: its value is dropped, as it would be
            // last in a block (R06.1.1, R06.4.8).
            Some(next::FnBody::Expr(e))
                if e.bare_try().is_none() && self.shallow(&ret) == Ty::Unit =>
            {
                self.tail_block(&[], Some(e), Some(&ret))
            }
            Some(next::FnBody::Expr(e)) => {
                let v = match e.bare_try() {
                    Some(_) => self.extent(e, Some(&ret)),
                    None => self.expr(e, Some(&ret)),
                };
                self.coerce(v, &ret)
            }
            None => match (&f.body, f.owner) {
                // A made fn: the source its variant stands for.
                (decls::Body::Synth(b), _) => self.synth_body(f, b, &params, &ret),
                // A trait's fn as a value: the impl's fn of `Self`'s type.
                (_, Some(Owner::Trait(tr))) => self.trait_dispatch(id, tr, &params),
                _ => {
                    let span = Span::new(0, 0);
                    self.err(span, Unbuilt::FnWithoutBody);
                    TExpr {
                        kind: TK::Error,
                        ty: Ty::Error,
                        span,
                    }
                }
            },
        };
        let calls = self.body_calls(&body);
        self.close_body(calls);
        self.b.frames = frames;
        let mut out = TypedFn {
            self_local: self.b.self_local,
            params,
            locals: std::mem::take(&mut self.b.locals),
            body,
            ret,
            region: self.b.region.take(),
            requires: Vec::new(),
            calls: Vec::new(),
            ctx: Vec::new(),
        };
        // Typed once checked: no later body changes this one's types (`SetTy::AddedAt`, `SetTy::Global`).
        self.zonk_fn(&mut out);
        self.settle_records();
        self.unfixed_targs(errs);
        out.requires = self.rejected_defaults();
        out.calls = self.b.calls.split_off(calls0);
        self.b.decl = None;
        self.made = top_made;
        self.b.module = self.program;
        self.b.region = None;
        self.b.doms = top_doms;
        self.b.owned = top_owned;
        self.b.memo_clears = top_clears;
        self.b.generics = Vec::new();
        self.b.n_sets = 0;
        self.b.self_local = None;
        self.b.scopes = vec![HashMap::new()];
        // An instance's arguments as its check fixed them, read while its variables are its own.
        if let Some(done) = &self.inst {
            self.inst_done = done.iter().map(|t| self.concrete(t)).collect();
        }
        for text in self.foreign_text(&format!("`{}`", f.name)) {
            self.errors
                .push(Msg::at(f.item.at(Span::default()), Msg::internal(text)));
        }
        self.b.reopen(outer);
        out
    }
}

/// The syntax of each of the program's top-level items `main`, in order.
fn statements(bodies: &dyn views::Bodies, items: &[ItemId]) -> Vec<(ItemId, next::Item)> {
    (items.iter())
        .filter_map(|id| Some((id.clone(), bodies.item(id)?)))
        .collect()
}

/// The name of a value `Checker::value` binds that is no `const`'s: no program can write it.
const HELD: &str = "$value";

/// The name of the `const` item `item` is, when `e` is its value.
fn const_name(item: &next::Item, e: &next::Expr) -> Option<String> {
    let Some(next::Decl::Const(c)) = item.decl() else {
        return None;
    };
    let value = c.value()?;
    (value.syntax().span() == e.syntax().span()).then_some(c.name()?.text().to_string())
}

/// The one name pattern `p` binds when it is a bare name, as `x` in `let x = ..`.
pub fn plain_name(p: &next::Pattern) -> Option<String> {
    let next::Pattern::Path(p) = p else {
        return None;
    };
    let mut seg = p.segments();
    let (Some(name), None, None) = (seg.next(), seg.next(), p.args()) else {
        return None;
    };
    Some(name.text().to_string())
}

/// Whether the `@!multitest` `m` reads a count of cases: `(until_eof)` does not. `None` for
/// arguments it does not take.
fn case_count(m: &next::Directive) -> Option<bool> {
    let args: Vec<next::Arg> = m.args().map_or_else(Vec::new, |a| a.args().collect());
    match &args[..] {
        [] => Some(true),
        [a] if a.label().is_none()
            && !a.is_mut()
            && matches!(a.value(), Some(next::Expr::Name(n))
                if n.ident().is_some_and(|t| t.text() == "until_eof")) =>
        {
            Some(false)
        }
        _ => None,
    }
}

/// The names a body binds that no declaration gave. A name's id is its text's, as a
/// declaration's is, so a body's ids never depend on its walk and never leave its answer.
#[derive(Default)]
pub(crate) struct BodySyms {
    texts: HashMap<Sym, String>,
}

impl BodySyms {
    /// The id `text` already has, a declaration's or this body's, without making one.
    pub(crate) fn of(&self, syms: &Syms, text: &str) -> Option<Sym> {
        let s = Sym::of(text);
        let had = (syms.find(s)).or_else(|| self.texts.get(&s).map(|t| t.as_str()));
        had.map(|t| cpl_next_decls::sym::collided(t, text, s))
    }
    /// The id of `text`: a declaration's, or else one of this body's own.
    pub(crate) fn intern(&mut self, syms: &Syms, text: &str) -> Sym {
        if let Some(s) = self.of(syms, text) {
            return s;
        }
        let s = Sym::of(text);
        self.texts.insert(s, text.to_string());
        s
    }
    /// The names a type written in this body finds: the declarations' and this body's own.
    pub(crate) fn over<'s>(&'s self, syms: &'s Syms) -> BodyNames<'s> {
        BodyNames { syms, body: self }
    }
    /// The text of `s`, a declaration's id or one of this body's.
    pub(crate) fn text<'s>(&'s self, syms: &'s Syms, s: Sym) -> &'s str {
        match self.texts.get(&s) {
            Some(t) => t,
            None => syms.text(s),
        }
    }
}

pub(crate) struct BodyNames<'a> {
    syms: &'a Syms,
    body: &'a BodySyms,
}

impl cpl_next_decls::sym::SymLookup for BodyNames<'_> {
    fn get(&self, text: &str) -> Option<Sym> {
        self.body.of(self.syms, text)
    }
    fn text(&self, s: Sym) -> &str {
        self.body.text(self.syms, s)
    }
}

/// Whether directive `m` is `@!multitest`.
fn multitest(m: &next::Directive) -> bool {
    let mark = m
        .name()
        .and_then(|n| cpl_next_syntax::grammar::Decorator::of(n.text()));
    mark == Some(cpl_next_syntax::grammar::Decorator::Multitest)
}

/// Whether `e` holds a `yield` of its own.
fn yields_in(e: &next::Expr) -> bool {
    (e.syntax().descendants()).any(|n| next::YieldStmt::cast(n).is_some())
}
