//! The new pipeline: declarations, typed tree, ownership, generic IR, whole-program link,
//! canonical IR, a reference interpreter and a C++ emitter.
//!
//! It accepts a small part of the language and refuses the rest: a diagnostic with no
//! code from `cpl-diag` is a refusal, not a verdict on the program. Nothing shipped depends on this crate: it is run by its own tests
//! until it accepts every program, and the landing that switches `cpl` to it deletes
//! what it replaces.

mod consts;
pub mod facade;
mod front;
mod inputs;
pub mod interact;
pub mod linked;
pub mod trace;

use crate::front::items::Source;
use cpl_contract::FileId;
use cpl_next_base::build::{Build, Checks, Judge};
use cpl_next_base::ids::{ItemId, SourceId};
use cpl_next_check as check;
use cpl_next_cpp as cpp;
use cpl_next_db::db::{Db, DbError};
use cpl_next_decls::views::MarkSearches;
use cpl_next_decls::{decls, diag, modules};
use cpl_next_ir::ir;
use cpl_next_ir::run::{Io, Limits, RunInput};
use cpl_next_link as inst;
use cpl_next_lower as lower;
use cpl_next_own as own;
use cpl_next_ty::ty;
use diag::kind_of;
pub use diag::Kind;
pub use diag::Unbuilt;
pub use modules::Roots;
use std::collections::HashMap;
use std::path::PathBuf;

pub use cpl_next_ir::run::{Outcome, Trap};

pub use cpl_next_base::msg::Stage;

/// Where a diagnostic is: a file of the program and a span of its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    /// `program` for the user's file, else the library module (`std.graph`).
    pub file: String,
    /// Byte offsets into that file's text.
    pub span: cpl_diag::Span,
    /// Of the span's start, from 1; the column counts bytes.
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub stage: Stage,
    pub kind: Kind,
    /// `None`: the layer that reported it does not know where yet.
    pub at: Option<At>,
    /// The library module it is from, when it has no place.
    pub module: Option<String>,
    /// The layer that found it, when `stage` reports it for another.
    pub layer: Option<&'static str>,
    /// The text without a verdict's code, or the refused feature.
    pub message: String,
    /// What to write instead, when the layer knows.
    pub help: Option<String>,
    /// Spans are of `at.file`, as `at.span` is.
    pub labels: Vec<cpl_diag::Label>,
    pub fixes: Vec<cpl_diag::Fix>,
    /// The text of `at.file`.
    src: Option<std::sync::Arc<str>>,
}

impl Diag {
    /// The query database could not answer: the pipeline is at fault, not the program.
    pub(crate) fn internal(e: &cpl_next_db::db::DbError) -> Diag {
        Diag {
            stage: Stage::Link,
            kind: Kind::Verdict(cpl_diag::codes::INTERNAL),
            at: None,
            module: None,
            layer: Some("db"),
            message: e.to_string(),
            help: None,
            labels: Vec::new(),
            fixes: Vec::new(),
            src: None,
        }
    }

    /// The code this diagnostic carries, when it is a verdict.
    pub fn code(&self) -> Option<&'static str> {
        match self.kind {
            Kind::Verdict(c) => Some(c.0),
            Kind::Refusal(_) => None,
        }
    }
    pub fn is_refusal(&self) -> bool {
        matches!(self.kind, Kind::Refusal(_))
    }

    /// The diagnostic every tool reads: an editor, lint, the judge's output. A refusal is
    /// `E0501`, the code of what is not supported.
    pub fn diagnostic(&self) -> cpl_diag::Diagnostic {
        let code = self
            .code()
            .map_or(cpl_diag::codes::UNSUPPORTED, cpl_diag::Code);
        let span = self
            .at
            .as_ref()
            .map_or(cpl_diag::Span::new(0, 0), |a| a.span);
        cpl_diag::Diagnostic {
            labels: self.labels.clone(),
            help: self.help.clone(),
            fixes: self.fixes.clone(),
            ..cpl_diag::msgs::check::NEXT_SAID
                .at(&[&self.message])
                .with_code(code)
                .error(span)
        }
    }

    /// [`cpl_diag::json::line`], with the layer, the file, the module, the refused feature and
    /// `text`, the line `Display` prints.
    pub fn json(&self) -> String {
        let lines = cpl_diag::LineIndex::new(self.src.as_deref().unwrap_or(""));
        let refusal = match &self.kind {
            Kind::Refusal(u) => Some(u.variant()),
            Kind::Verdict(_) => None,
        };
        let (file, shown) = (self.at.as_ref().map(|a| a.file.as_str()), self.to_string());
        let own = [
            ("stage", Some(self.stage.name())),
            ("file", file),
            ("module", self.module.as_deref()),
            ("text", Some(shown.as_str())),
            ("refusal", refusal.as_deref()),
        ];
        cpl_diag::json::line(&self.diagnostic(), &lines, &own)
    }

    /// `m` placed in its file.
    fn new(stage: Stage, m: &diag::Msg, loaded: &modules::Loaded) -> Diag {
        let local = |at: &SourceId| loaded.text_of(at).span(at);
        let src = m.at.as_ref().map(|at| loaded.text_of(at).text.clone());
        let at = m.at.as_ref().map(|at| {
            let (module, span) = (loaded.text_of(at), loaded.text_of(at).span(at));
            let (line, col) = module.line_col(span.start);
            At {
                file: module.name.clone(),
                span,
                line,
                col,
            }
        });
        let kind = kind_of(m);
        let message = match &kind {
            Kind::Verdict(_) => m.text.clone(),
            Kind::Refusal(u) => u.to_string(),
        };
        Diag {
            stage,
            kind,
            at,
            module: m.module.clone(),
            layer: m.layer,
            message,
            help: m.help.clone(),
            labels: (m.labels.iter())
                .map(|(at, message)| cpl_diag::Label {
                    span: local(at),
                    message: message.clone(),
                })
                .collect(),
            fixes: (m.fixes.iter())
                .map(|f| cpl_diag::Fix {
                    title: f.title.clone(),
                    edits: f
                        .edits
                        .iter()
                        .map(|(at, t)| (local(at), t.clone()))
                        .collect(),
                })
                .collect(),
            src,
        }
    }
}

/// Whether two spans share a byte; an empty span is the byte it is at.
fn overlaps(a: cpl_diag::Span, b: cpl_diag::Span) -> bool {
    a.start < b.end.max(b.start + 1) && b.start < a.end.max(a.start + 1)
}

/// A fn's unit: from its signature, whose place `at` is, to the end of its body.
fn fn_extent(db: &Db, at: &SourceId) -> SourceId {
    use cpl_next_syntax::ast::{self, AstNode};
    let item = db
        .get::<crate::front::items::ItemOf>(&at.item)
        .ok()
        .flatten();
    let end = item.and_then(|i| {
        (cpl_next_syntax::SyntaxNode::new_root(i.green).descendants())
            .filter_map(ast::FnDecl::cast)
            .find(|f| f.signature_span().start == at.span.start)
            .map(|f| f.syntax().span().end)
    });
    at.item.at(cpl_diag::Span::new(
        at.span.start,
        end.unwrap_or(at.span.end),
    ))
}

/// Whether two places share a byte of one item.
fn overlaps_in(a: &SourceId, b: &SourceId) -> bool {
    a.item == b.item && overlaps(a.span, b.span)
}

/// The one printer of a diagnostic: `check: program:3:5: E0301: text`, and its help on the
/// next line.
impl std::fmt::Display for Diag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: ", self.stage.name())?;
        if let Some(a) = &self.at {
            write!(f, "{}:{}:{}: ", a.file, a.line, a.col)?;
        }
        for part in [self.module.as_deref(), self.layer].into_iter().flatten() {
            write!(f, "{part}: ")?;
        }
        match &self.kind {
            Kind::Verdict(c) => write!(f, "{}: ", c.0)?,
            Kind::Refusal(_) => f.write_str("slice: ")?,
        }
        f.write_str(&self.message)?;
        match &self.help {
            Some(h) => write!(f, "\n  = help: {h}"),
            None => Ok(()),
        }
    }
}

/// A form of the IR the reference interpreter, the tests' oracle, can run (contract 07).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// Instances as linked.
    Raw,
    /// After function values are made explicit.
    Canonical,
}

/// A stage of the IR that `cpl-next dump-ir --stage` prints: lowering's generic fns, the linked
/// instances once ownership settled their copies, then canonical and optimized.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IrStage {
    Raw,
    Owned,
    Canonical,
    Optimized,
    /// Not IR: each binding's frozen and lent places, from ownership's reporting walk.
    Borrows,
}

impl IrStage {
    /// Each stage, by the name `--stage` takes.
    const NAMES: [(&str, IrStage); 5] = [
        ("raw", IrStage::Raw),
        ("owned", IrStage::Owned),
        ("canonical", IrStage::Canonical),
        ("optimized", IrStage::Optimized),
        ("borrows", IrStage::Borrows),
    ];

    pub fn named(name: &str) -> Option<IrStage> {
        (Self::NAMES.iter())
            .find(|(n, _)| *n == name)
            .map(|(_, s)| *s)
    }
}

/// Each of `fs` as its `Debug` shows it, one after another.
fn dumped<'a, T: ir::IrStage + std::fmt::Debug + 'a>(
    fs: impl IntoIterator<Item = &'a ir::Func<T>>,
) -> String {
    fs.into_iter().map(|f| format!("{f:#?}\n")).collect()
}

/// `p`'s tables, each sorted by its keys in `items`' order: the part of `emitted` that is
/// hash maps, fixed once where the declarations are at hand.
fn tables(p: &inst::Program, items: &dyn cpl_next_decls::views::Items) -> String {
    use cpl_next_ir::order::Ordered;
    use std::fmt::Debug;
    fn by_key<K: Ordered + Debug, V: Debug>(
        m: &HashMap<K, V>,
        items: &dyn cpl_next_decls::views::Items,
    ) -> String {
        let mut kv: Vec<(&K, &V)> = m.iter().collect();
        kv.sort_by(|a, b| a.0.cmp_in(b.0, items));
        format!("{kv:?}\n")
    }
    [
        by_key(&p.index, items),
        by_key(&p.shown, items),
        by_key(&p.structs, items),
        by_key(&p.sums, items),
        by_key(&p.shares, items),
    ]
    .concat()
}

pub(crate) struct Compiled {
    prog: inst::Program,
    /// The program's tables, each in the declarations' order (`emitted`).
    tables: String,
    /// The line of the user's file each of the program's origins is on (`Program::origins`).
    lines: Vec<u32>,
    canon: Vec<ir::Func<inst::CTy>>,
    /// What the fast engine and the C++ run: canonical IR less the checks the facts prove.
    opt: Vec<ir::Func<inst::CTy>>,
    proved: Vec<cpl_next_ir::ir::Proved>,
    /// What a run may use, from the snapshot's judge.
    limits: Limits,
}

/// Every layer through lowering, each run whatever an earlier one found (contracts 1-3).
pub(crate) struct Front {
    loaded: modules::Loaded,
    /// What the parser could not read; a later layer says nothing there.
    rejected: Vec<SourceId>,
    d: std::sync::Arc<decls::Decls>,
    t: std::sync::Arc<check::BodyAnswer>,
    /// The top level lowered and marked, and the bodies it and link reached, as lowered.
    top: Arc<lower::Lowered>,
    written: Vec<ir::Func<ty::Ty>>,
    /// Each program fn's body, answered alone, and the domains the top level and they declare.
    fn_bodies: Vec<(ty::FnId, std::sync::Arc<check::BodyAnswer>)>,
    domains: check::Domains,
    diags: Vec<Diag>,
    /// The program linked and its ownership decided, where it checked clean and the caller
    /// asked for it.
    linked: Option<(inst::Program, own::Owned)>,
}

/// What [`Reached`] reads of the declarations: signatures, names and fn facts.
pub(crate) trait Views:
    cpl_next_decls::views::Signatures + cpl_next_decls::views::Names + cpl_next_decls::views::FnFacts
{
}
impl<T> Views for T where
    T: cpl_next_decls::views::Signatures
        + cpl_next_decls::views::Names
        + cpl_next_decls::views::FnFacts
{
}

/// A fn and the type arguments an instance of it is asked at.
type Asked = (ty::FnId, Vec<ty::Ty>);
use std::sync::Arc;

/// The bodies link reaches beyond the top level's lowering, each from its keyed answers: a
/// fn's body, a context copy, a library const and a fields-walking fn's instance (R08.2.13),
/// each lowered alone and marked lent where it lends. What each says is its answer's, read by
/// the key link reached it under ([`Reached::said`]).
pub(crate) struct Reached<'a> {
    keyed: &'a linked::DbKeyed<'a>,
    build: Build,
    items: &'a dyn cpl_next_decls::views::Signatures,
    names: &'a dyn cpl_next_decls::views::Names,
    facts: &'a dyn cpl_next_decls::views::FnFacts,
    lends: linked::DbLends<'a>,
    /// The context copy each answer so far asks for, by the copy it names: the ask is the
    /// copy's key, and a `Ctx` key names it by its hash.
    asks: std::cell::RefCell<HashMap<(ty::FnId, u64), check::CopyAsk>>,
    /// The globals' types as the top level's marks left them; which are `var`s.
    marked: Vec<ty::Ty>,
    mutable: Vec<bool>,
    /// The top level, a body like any other: its lowered fns as marked, the domains it
    /// declares and what it gives sets.
    top: Arc<inst::Reached>,
}

impl<'a> Reached<'a> {
    /// The bodies the program at `root` reaches under `build`, its top level read by key
    /// like every other body.
    pub(crate) fn program<D: Views + 'a>(
        keyed: &'a linked::DbKeyed<'a>,
        build: &Build,
        d: &'a D,
        root: &FileId,
    ) -> Result<Self, DbError> {
        let (top, low) = keyed.top_of(root)?;
        Ok(Self::of(keyed, build, d, &top, &low))
    }
    /// The bodies a constant's run reaches.
    pub(crate) fn run<D: Views + 'a>(
        keyed: &'a linked::DbKeyed<'a>,
        build: &Build,
        d: &'a D,
        run: &consts::RunKey,
    ) -> Result<Self, DbError> {
        let (top, low) = keyed.run_of(run)?;
        Ok(Self::of(keyed, build, d, &top, &low))
    }
    fn of<D: Views + 'a>(
        keyed: &'a linked::DbKeyed<'a>,
        build: &Build,
        d: &'a D,
        top: &check::BodyAnswer,
        low: &lower::Lowered,
    ) -> Self {
        let lends = keyed.lends();
        let mutable: Vec<bool> = low.globals.iter().map(|g| g.row.mutable).collect();
        let marked: Vec<ty::Ty> = low.globals.iter().map(|g| g.ty.clone()).collect();
        let domains = (top.domains.iter())
            .map(|(i, x)| (i.clone(), lower::lowered_dom(d, i, x)))
            .collect();
        let r = Reached {
            keyed,
            build: build.clone(),
            items: d,
            names: d,
            facts: d,
            lends,
            asks: Default::default(),
            marked,
            mutable,
            top: Arc::new(inst::Reached {
                funcs: low.funcs.clone(),
                domains,
                adds: top.adds.clone(),
                globals: low.globals.clone(),
            }),
        };
        r.ask(&top.copies);
        r
    }
    /// The run linked from its top level's fns, the fns `fns` and every global, with
    /// events or not, `trace` the fns filling `@role(trace)`: the program and what link reached.
    /// The run linked from its top level's fns, the fns `fns` and every global, and its
    /// ownership decided once, after link, over the top level and every body link reached:
    /// the program, what link reached and ownership's answer. Every build reaches its
    /// program this way.
    pub(crate) fn build(
        &self,
        trace: &[ty::FnId],
        values: &dyn check::Consts,
        fns: &[ir::FuncKey],
        events: bool,
    ) -> (inst::Program, Vec<inst::Reach>, own::Owned) {
        let (mut prog, reach) = self.link(trace, values, fns, events);
        let bodies: Vec<ir::Func<ty::Ty>> = linked_bodies(self, &reach).map(|(_, f)| f).collect();
        let owned = own::after(
            &inputs::OwnView(self.items),
            &mut prog,
            self.top.funcs.iter().chain(&bodies),
        );
        (prog, reach, owned)
    }
    fn link(
        &self,
        trace: &[ty::FnId],
        values: &dyn check::Consts,
        fns: &[ir::FuncKey],
        events: bool,
    ) -> (inst::Program, Vec<inst::Reach>) {
        let rows = Default::default();
        let v = inst::Inputs {
            decls: &inputs::LinkView::new(self.items, self.names, &rows),
            trace,
            fns: &inputs::Given::of(&self.top.funcs),
            bodies: self,
            structs: &|s| lower::fields(self.items, values, s),
        };
        inst::link(v, &roots(fns, self.top.globals.len()), events)
    }
    /// One body group lowered, marked against what each fn it calls lends and the globals
    /// as the top level marked them.
    fn marked_in(&self, fs: &[ir::Func<ty::Ty>]) -> Vec<ir::Func<ty::Ty>> {
        let mut bodies: HashMap<ir::FuncKey, ir::Func<ty::Ty>> =
            fs.iter().map(|f| (f.key.clone(), f.clone())).collect();
        let mut globals = self.marked.clone();
        lend_marks(
            self.items,
            &mut bodies,
            &mut globals,
            &self.mutable,
            &self.lends,
        );
        let mut keys: Vec<ir::FuncKey> = bodies.keys().cloned().collect();
        cpl_next_ir::order::sort_in(&mut keys, self.items);
        keys.iter().filter_map(|k| bodies.remove(k)).collect()
    }
    fn reached(
        &self,
        low: Option<&lower::Lowered>,
        ds: &[(ty::DomId, check::DomInfo)],
        adds: &ty::SetAdds,
    ) -> Arc<inst::Reached> {
        let domains = ds
            .iter()
            .map(|(i, x)| (i.clone(), lower::lowered_dom(self.items, i, x)));
        Arc::new(inst::Reached {
            funcs: low.map_or_else(Vec::new, |l| self.marked_in(&l.funcs)),
            domains: domains.collect(),
            adds: adds.clone(),
            globals: Vec::new(),
        })
    }
    /// Keeps each context copy `copies` asks for, by the copy it names.
    fn ask(&self, copies: &[check::CopyAsk]) {
        let mut asks = self.asks.borrow_mut();
        for c in copies {
            asks.entry(c.copy()).or_insert_with(|| c.clone());
        }
    }
    /// The context copies asked so far, in the order their fns are declared.
    fn asked(&self) -> Vec<(ty::FnId, u64)> {
        let mut out: Vec<_> = self.asks.borrow().keys().copied().collect();
        out.sort_by_key(|(g, c)| (cpl_next_decls::views::Items::fn_place(self.items, *g), *c));
        out
    }
    fn copy_ask(&self, g: ty::FnId, c: u64) -> Option<check::CopyAsk> {
        self.asks.borrow().get(&(g, c)).cloned()
    }
    /// What reaching `r` says: its answer's errors and what is said of its fn beyond them, then
    /// lowering's errors.
    pub(crate) fn said(&self, r: &inst::Reach) -> (Vec<diag::Msg>, Vec<diag::Msg>) {
        let (keyed, build) = (self.keyed, &self.build);
        let errors = |l: Option<Arc<lower::Lowered>>| l.map_or_else(Vec::new, |l| l.errors.clone());
        let of_fn = |g: ty::FnId, msgs: &[diag::Msg], tf: &check::TypedFn| {
            let mut out = msgs.to_vec();
            out.extend(fn_said(keyed, self.facts, g));
            out.extend(decided(keyed, g, tf));
            out
        };
        match r {
            inst::Reach::Body(ir::FuncKey::Decl(g)) => match keyed.body_answer(build, *g) {
                Some(a) => (
                    of_fn(*g, &a.msgs, &a.typed),
                    errors(keyed.lowered_answer(build, *g)),
                ),
                None => Default::default(),
            },
            inst::Reach::Body(ir::FuncKey::Ctx(g, c)) => {
                let Some(ask) = self.copy_ask(*g, *c) else {
                    return Default::default();
                };
                match keyed.copy_answer(build, &ask) {
                    Some(a) => (
                        of_fn(*g, &a.msgs, &a.typed),
                        errors(keyed.lowered_copy(build, &ask)),
                    ),
                    None => Default::default(),
                }
            }
            inst::Reach::Body(ir::FuncKey::Const(c)) => match keyed.const_answer(*c) {
                Some(_) => (Vec::new(), errors(keyed.lowered_const(*c))),
                None => Default::default(),
            },
            inst::Reach::Body(_) => Default::default(),
            inst::Reach::Instance(g, targs, chain) => {
                if !keyed.body_answer(build, *g).is_some_and(|a| a.per_instance) {
                    return Default::default();
                }
                let key = check::body_key(self.items.f(*g));
                let Some(a) = keyed.instance_answer(build, &key, targs, chain) else {
                    return Default::default();
                };
                let lowered = match a.copy {
                    Some(_) => errors(keyed.lowered_instance(build, &key, targs, chain)),
                    None => Vec::new(),
                };
                (a.msgs.clone(), lowered)
            }
        }
    }
}

impl inst::Reachable for Reached<'_> {
    fn body(&self, k: &ir::FuncKey) -> Option<Arc<inst::Reached>> {
        let (keyed, build) = (self.keyed, &self.build);
        match k {
            ir::FuncKey::Main => Some(self.top.clone()),
            ir::FuncKey::Decl(g) => {
                let a = keyed.body_answer(build, *g)?;
                self.ask(&a.copies);
                let l = keyed.lowered_answer(build, *g);
                Some(self.reached(l.as_deref(), &a.domains, &a.adds))
            }
            ir::FuncKey::Ctx(g, c) => {
                let ask = self.copy_ask(*g, *c)?;
                let a = keyed.copy_answer(build, &ask)?;
                self.ask(&a.copies);
                let l = keyed.lowered_copy(build, &ask);
                Some(self.reached(l.as_deref(), &a.domains, &a.adds))
            }
            ir::FuncKey::Const(c) => {
                let (a, l) = (keyed.const_answer(*c)?, keyed.lowered_const(*c)?);
                Some(Arc::new(inst::Reached {
                    funcs: l.funcs.clone(),
                    domains: Vec::new(),
                    adds: a.adds.clone(),
                    globals: Vec::new(),
                }))
            }
            _ => None,
        }
    }
    fn instance(
        &self,
        g: ty::FnId,
        targs: &[ty::Ty],
        chain: &[Asked],
    ) -> Option<(u64, Arc<inst::Reached>)> {
        let (keyed, build) = (self.keyed, &self.build);
        if !keyed.body_answer(build, g).is_some_and(|a| a.per_instance) {
            return None;
        }
        let key = check::body_key(self.items.f(g));
        let a = keyed.instance_answer(build, &key, targs, chain)?;
        self.ask(&a.copies);
        let c = a.copy?;
        let l = keyed.lowered_instance(build, &key, targs, chain);
        Some((c, self.reached(l.as_deref(), &a.domains, &a.adds)))
    }
    fn impl_copy(&self, copy: &ir::FuncKey, g: ty::FnId) -> Option<ir::FuncKey> {
        let ir::FuncKey::Ctx(t, c) = copy else {
            return None;
        };
        let ask = self.copy_ask(*t, *c)?;
        let a = check::impl_ask(self.items, self.names, &ask, g)?;
        self.ask(std::slice::from_ref(&a));
        let (g, c) = a.copy();
        Some(ir::FuncKey::Ctx(g, c))
    }
}

/// The bodies link reached beyond the program's lowering, by key: ownership reads them as
/// written.
pub(crate) fn linked_bodies<'r>(
    reached: &'r Reached,
    reach: &'r [inst::Reach],
) -> impl Iterator<Item = (ir::FuncKey, ir::Func<ty::Ty>)> + 'r {
    use inst::Reachable;
    reach.iter().flat_map(move |r| {
        let got = match r {
            inst::Reach::Body(k) => reached.body(k),
            inst::Reach::Instance(g, ts, chain) => reached.instance(*g, ts, chain).map(|x| x.1),
        };
        got.into_iter()
            .flat_map(|r| r.funcs.clone())
            .map(|f| (f.key.clone(), f))
    })
}

/// The top level's fns and globals marked lent where they lend, against what each fn they
/// call lends.
pub(crate) fn mark_top(
    d: &dyn cpl_next_decls::views::Signatures,
    top: &mut lower::Lowered,
    lends: &dyn own::LendSigs,
) {
    let mutable: Vec<bool> = top.globals.iter().map(|g| g.row.mutable).collect();
    let mut marked: Vec<ty::Ty> = top.globals.iter().map(|g| g.ty.clone()).collect();
    let order: Vec<ir::FuncKey> = top.funcs.iter().map(|f| f.key.clone()).collect();
    let mut by_key: HashMap<ir::FuncKey, ir::Func<ty::Ty>> =
        (top.funcs.drain(..)).map(|f| (f.key.clone(), f)).collect();
    lend_marks(d, &mut by_key, &mut marked, &mutable, lends);
    top.funcs = order.iter().filter_map(|k| by_key.remove(k)).collect();
    for (g, t) in top.globals.iter_mut().zip(&marked) {
        g.ty = t.clone();
    }
}

/// What reached bodies say, each checked error once.
#[derive(Default)]
struct Said {
    checked: Vec<diag::Msg>,
    lowered: Vec<diag::Msg>,
}
impl Said {
    fn take(&mut self, (checked, lowered): (Vec<diag::Msg>, Vec<diag::Msg>)) {
        for m in checked {
            if !self.checked.contains(&m) {
                self.checked.push(m);
            }
        }
        self.lowered.extend(lowered);
    }
}

/// Marks one body group lent where it lends (`own::lend_marks`), and says what each declared
/// fn's body in it lends: the one place before link the new pipeline runs ownership, for the
/// top level, each body link reaches and each `lends` answer.
pub(crate) fn lend_marks(
    d: &dyn cpl_next_decls::views::Signatures,
    funcs: &mut HashMap<ir::FuncKey, ir::Func<ty::Ty>>,
    globals: &mut [ty::Ty],
    mutable: &[bool],
    sigs: &dyn own::LendSigs,
) -> HashMap<ty::FnId, own::LendSig> {
    own::lend_marks(&inputs::OwnView(d), funcs, globals, mutable, sigs)
}

/// `es`, said by `stage`, but for what lies where the parser could not read.
fn staged(
    stage: Stage,
    es: &[diag::Msg],
    loaded: &modules::Loaded,
    rejected: &[SourceId],
) -> Vec<Diag> {
    let unread = |m: &&diag::Msg| {
        (m.at.as_ref()).is_some_and(|a| rejected.iter().any(|p| overlaps_in(p, a)))
    };
    (es.iter())
        .filter(|m| stage == Stage::Syntax || !unread(m))
        .map(|e| Diag::new(stage, e, loaded))
        .collect()
}

/// What of the program a whole check seeds: the library modules whose every fn it checks, and
/// the top-level items it checks in order. A keyed answer's check seeds nothing and checks only
/// what its answer asks for (structure.md change 1b).
pub(crate) struct Seed<'s> {
    pub top: &'s [ItemId],
}

/// A check over `d`: the declared domains, and with `seed` the program's items and bodies.
pub(crate) fn checker<'a>(
    d: &'a decls::Decls,
    bodies: &'a dyn cpl_next_decls::views::Bodies,
    answers: check::Answers<'a>,
    build: Build,
    prior: &check::Ids,
    seed: Option<Seed>,
) -> check::Checker<'a> {
    let v = check::Views {
        items: d,
        names: d,
        item_errors: d,
        facts: d,
        rows: d,
        marks: d,
        role_structs: d,
        shapes: d,
        methods: d,
        doms: d,
        tables: d,
        top: d,
        syms: &d.syms,
        program: d.program,
    };
    let mut c = check::Checker::new(v, bodies, answers, build, prior);
    for k in &d.dom_keys {
        c.declared_dom(k.clone());
    }
    for (i, name) in &d.fresh_doms {
        c.fresh_dom(i.clone(), name);
    }
    let Some(Seed { top }) = seed else {
        return c;
    };
    for (at, code, msg) in &d.misdeclared {
        c.misdeclared(at.clone(), *code, msg.clone());
    }
    for (id, at) in &d.test_fns {
        c.test_fn(*id, at.clone());
    }
    for (id, at) in &d.interactor_fns {
        c.interactor_fn(*id, at.clone());
    }
    for id in top {
        c.top(id.clone());
    }
    for s in d.structs.ids() {
        if d.seen(d.structs[s].module) {
            c.sized(s);
        }
        c.fields(s);
    }
    c
}

/// Whether fn `id`'s body is answered as soon as its module is checked. A made fn (a record's
/// impls, a derived one) and one of an impl that is not live are answered once link reaches them.
fn answered_alone(d: &dyn cpl_next_decls::views::Items, id: ty::FnId) -> bool {
    let f = d.f(id);
    let later = |i: decls::ImplId| {
        let made = matches!(d.imp(i).for_, ty::Ty::Struct(s, ..) if d.s(s).record);
        !d.live(i) || made
    };
    !matches!(f.body, decls::Body::Synth(_))
        && !matches!(f.owner, Some(decls::Owner::Impl(i)) if later(i))
}

/// What is said of fn `g` beyond its body's own errors: its `_` result's call cycle and its
/// growing instantiations.
fn fn_said(
    keyed: &dyn check::Keyed,
    facts: &dyn cpl_next_decls::views::FnFacts,
    g: ty::FnId,
) -> Vec<diag::Msg> {
    let cycle = facts.ret_hole(g).then(|| keyed.ret_cycle(g)).flatten();
    cycle.into_iter().chain(keyed.expansive(g)).collect()
}

/// The `@reject`ed defaults body `tf` of `g` decides for its callees. Only a generic call can.
fn decided(keyed: &dyn check::Keyed, g: ty::FnId, tf: &check::TypedFn) -> Vec<diag::Msg> {
    if !tf.calls.iter().any(|c| !c.2.is_empty()) {
        return Vec::new();
    }
    keyed
        .inherited(g)
        .map_or_else(Vec::new, |i| i.decided.clone())
}

/// Each of `fns` in `scope`, answered alone and said: its body's errors and what is said of it
/// beyond them, each once.
fn said_alone(
    db: &Db,
    (scope, build): (&linked::Scope, &Build),
    items: &dyn cpl_next_decls::views::Items,
    facts: &dyn cpl_next_decls::views::FnFacts,
    keyed: &dyn check::Keyed,
    fns: Vec<ty::FnId>,
) -> Result<Vec<diag::Msg>, DbError> {
    let mut said: Vec<diag::Msg> = Vec::new();
    for id in fns.into_iter().filter(|&id| answered_alone(items, id)) {
        let Some(a) = db.get::<linked::Body>(&(scope.clone(), build.clone(), true, id))? else {
            continue;
        };
        let more = (a.0.msgs.iter().cloned())
            .chain(fn_said(keyed, facts, id))
            .chain(decided(keyed, id, &a.0.typed));
        for m in more {
            if !said.contains(&m) {
                said.push(m);
            }
        }
    }
    Ok(said)
}

/// A whole build's link roots: every fn of `fns` and the first `globals` globals.
pub(crate) fn roots(fns: &[ir::FuncKey], globals: usize) -> inst::Roots {
    inst::Roots {
        fns: fns.to_vec(),
        globals: (0..globals).map(cpl_next_ir::whole::GlobalId).collect(),
    }
}

/// Link, then ownership on the linked instances (contract 4), where the program checked clean:
/// the program, its copies settled, and ownership's diagnostics.
fn back(f: &mut Front) -> Option<(inst::Program, Vec<Diag>, own::Owned)> {
    let (prog, mut owned) = f.linked.take()?;
    let diags = staged(
        Stage::Own,
        &std::mem::take(&mut owned.errors),
        &f.loaded,
        &f.rejected,
    );
    Some((prog, diags, owned))
}

/// `judge` is the judge the snapshot is built for; it is the tool's to resolve (contract 0).
/// `link` asks for the program linked where it checked clean, with events or not.
fn front(db: &Db, root: &FileId, build: &Build, link: Option<bool>) -> Result<Front, DbError> {
    let loaded = crate::front::load(db, root);
    // What the parser could not read is checked as error nodes; a later layer says nothing
    // on what the parser rejected, and every other unit is checked as if it were alone.
    let rejected: Vec<SourceId> = (loaded.poisoned.iter().cloned())
        .chain(loaded.errors.iter().filter_map(|m| m.at.clone()))
        .collect();
    let diags = |stage, es: &[diag::Msg]| staged(stage, es, &loaded, &rejected);
    let mut out = diags(Stage::Syntax, &loaded.errors);
    // `std` is the db's own `StdLib`, which `decls` reads: decls reads no query that reads it.
    let d = db.get::<linked::Declared>(root)?.0;
    out.extend(diags(Stage::Decls, &d.errors));
    let keyed = linked::DbKeyed::program(db, root, build);
    let values = keyed.values();
    let t = db.get::<linked::Top>(&(root.clone(), build.clone()))?.0;
    out.extend(diags(Stage::Check, &t.msgs));
    let top_decided = check::top_decided(&keyed, &t.typed.calls);
    out.extend(diags(Stage::Check, &top_decided));
    let top = db
        .get::<linked::MarkedTop>(&(root.clone(), build.clone()))?
        .0;
    out.extend(diags(Stage::Lower, &top.errors));
    let reached = Reached::program(&keyed, build, &*d, root)?;
    let mut said = Said::default();
    let mut said_keys: std::collections::HashSet<ir::FuncKey> = Default::default();
    let mut written: Vec<ir::Func<ty::Ty>> = Vec::new();
    let mut root_fns: Vec<ir::FuncKey> = top.funcs.iter().map(|f| f.key.clone()).collect();
    // Each body of the program's own fns and of the library fns a mark search traces is answered
    // and said, linked or not.
    let mut fn_bodies = Vec::new();
    for id in d.fns.ids() {
        let program = d.of_program(d.f(id).module) || MarkSearches::traces(&*d, id);
        if !program || !answered_alone(&*d, id) {
            continue;
        }
        if let Some(a) = keyed.body_answer(build, id) {
            let k = ir::FuncKey::Decl(id);
            if let Some(r) = inst::Reachable::body(&reached, &k) {
                root_fns.extend(r.funcs.iter().map(|f| f.key.clone()));
                written.extend(r.funcs.iter().cloned());
            }
            said.take(reached.said(&inst::Reach::Body(k.clone())));
            said_keys.insert(k);
            fn_bodies.push((id, a));
        }
    }
    // So is each context copy of those fns the top level or their bodies ask for, and each one
    // those copies ask for in turn.
    loop {
        let fresh: Vec<ir::FuncKey> = (reached.asked().into_iter())
            .filter(|(g, _)| said_keys.contains(&ir::FuncKey::Decl(*g)))
            .map(|(g, c)| ir::FuncKey::Ctx(g, c))
            .filter(|k| !said_keys.contains(k))
            .collect();
        if fresh.is_empty() {
            break;
        }
        for k in fresh {
            if let Some(r) = inst::Reachable::body(&reached, &k) {
                root_fns.extend(r.funcs.iter().map(|f| f.key.clone()));
                written.extend(r.funcs.iter().cloned());
            }
            said.take(reached.said(&inst::Reach::Body(k.clone())));
            said_keys.insert(k);
        }
    }
    let Said { checked, lowered } = std::mem::take(&mut said);
    out.extend(diags(Stage::Check, &checked));
    out.extend(diags(Stage::Lower, &lowered));
    let clean = loaded.errors.is_empty() && t.msgs.is_empty() && d.errors.is_empty();
    let clean = clean && top_decided.is_empty();
    let clean = clean && checked.is_empty() && lowered.is_empty();
    let linked = match link {
        Some(events) if clean => {
            let (prog, reach, owned) = reached.build(
                cpl_next_decls::views::Marks::role_fns(&*d, decls::Role::Trace),
                &values,
                &root_fns,
                events,
            );
            let fresh: Vec<inst::Reach> = (reach.into_iter())
                .filter(|r| !matches!(r, inst::Reach::Body(k) if said_keys.contains(k)))
                .collect();
            for r in &fresh {
                said.take(reached.said(r));
            }
            written.extend(linked_bodies(&reached, &fresh).map(|(_, f)| f));
            let Said { checked, lowered } = said;
            out.extend(diags(Stage::Check, &checked));
            out.extend(diags(Stage::Lower, &lowered));
            (checked.is_empty() && lowered.is_empty()).then_some((prog, owned))
        }
        _ => None,
    };
    let mut domains = check::Domains::default();
    domains.extend(t.domains.iter().cloned());
    for (_, a) in &fn_bodies {
        domains.extend(a.domains.iter().cloned());
    }
    Ok(Front {
        loaded,
        rejected,
        d,
        t,
        top,
        written,
        fn_bodies,
        domains,
        diags: out,
        linked,
    })
}

/// Reads into `db` each file `missing` says a load lacks, from disk, until a pass reads
/// none: what is still missing then cannot be read, and the load says so. Each pass but the
/// last reads a file `db` lacked, so there are at most as many passes as files. It sets
/// inputs, so no query calls it. Returns the files it read.
pub(crate) fn read_missing(
    db: &Db,
    missing: impl Fn() -> Vec<PathBuf>,
) -> Result<Vec<FileId>, DbError> {
    let mut read = Vec::new();
    loop {
        let before = read.len();
        for path in missing() {
            if let Ok(text) = std::fs::read_to_string(&path) {
                let file = FileId::new(&path.display().to_string());
                db.set::<Source>(file.clone(), text.into())?;
                read.push(file);
            }
        }
        if read.len() == before {
            return Ok(read);
        }
    }
}

/// Each std module and the diagnostics it has when every one of its fns is checked, not
/// only those a program reaches: std as a program (suite 4 of plan/end-state.toml).
/// Each of `db`'s std modules' diagnostics, in `StdModules` order: its group's bodies checked
/// over std alone, each group once.
pub(crate) fn std_unchecked(
    db: &Db,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<(String, Vec<Diag>)> {
    let groups = match db.get::<crate::front::StdComponents>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(modules::STD.into(), vec![Diag::internal(&e)])],
    };
    let index = match db.get::<crate::front::StdIndexed>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(modules::STD.into(), vec![Diag::internal(&e)])],
    };
    let mut by = vec![Vec::new(); index.names.len()];
    for (m, ds) in (0..groups.len()).flat_map(|c| std_group_unchecked(db, c, judge, checks)) {
        by[m] = ds;
    }
    (index.names.iter().zip(by))
        .filter(|(m, _)| Some(*m) != index.prelude_module.as_ref())
        .map(|(m, ds)| (m.clone(), ds))
        .collect()
}

/// Checks each of `db`'s std modules as the program that only uses it, in a file named for
/// it, which it sets and removes again: what each group checked alone must say.
#[cfg(test)]
pub(crate) fn std_unchecked_by_module(
    db: &Db,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<(usize, Vec<Diag>)> {
    let index = match db.get::<crate::front::StdIndexed>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    (index.names.iter().enumerate())
        .filter(|(_, m)| Some(*m) != index.prelude_module.as_ref())
        .map(|(i, m)| {
            let root = FileId::new(m);
            let ds = std_unchecked_in(db, &root, m, judge, checks);
            match db.remove::<Source>(&root) {
                Ok(()) => (i, ds),
                Err(e) => (i, vec![Diag::internal(&e)]),
            }
        })
        .collect()
}

/// The diagnostics of std group `c`'s own modules, by `StdModules` place: every
/// body of the group checked over std alone, with no program to reach or to slice it.
pub(crate) fn std_group_unchecked(
    db: &Db,
    c: usize,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<(usize, Vec<Diag>)> {
    let got = (db.get::<crate::front::StdIndexed>(&()))
        .and_then(|i| Ok((i, db.get::<crate::front::StdComponents>(&())?)));
    let (index, groups) = match got {
        Ok(x) => x,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    let own: Vec<usize> = (groups[c].modules.iter().copied())
        .filter(|&i| Some(&index.names[i]) != index.prelude_module.as_ref())
        .collect();
    let loaded = crate::front::load_std(db);
    let d = match db.get::<linked::StdDeclared>(&()) {
        Ok(d) => d.0,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    let at: Vec<decls::ModId> = (own.iter())
        .filter_map(|&i| d.module_names.iter().position(|n| *n == index.names[i]))
        .map(decls::ModId)
        .collect();
    let build = Build::program(judge.cloned(), checks);
    let keyed = linked::DbKeyed::std(db, &build);
    let values = keyed.values();
    let fns = (d.fns.ids())
        .filter(|&id| at.contains(&d.f(id).module))
        .collect();
    let said = match said_alone(db, (&linked::Scope::Std, &build), &*d, &*d, &keyed, fns) {
        Ok(said) => said,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    let mut t = checker(
        &d,
        &loaded,
        crate::check::Answers {
            consts: &values,
            keyed: &keyed,
        },
        build,
        &check::Ids::default(),
        Some(crate::Seed { top: &[] }),
    )
    .finish();
    t.msgs.extend(check::top_decided(&keyed, &t.typed.calls));
    let ds: Vec<Diag> = (staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(staged(Stage::Check, &t.msgs, &loaded, &[]))
        .chain(staged(Stage::Check, &said, &loaded, &[]))
        .collect();
    let of = |d: &Diag| (d.at.as_ref().map(|a| a.file.clone())).or(d.module.clone());
    (own.into_iter())
        .map(|i| {
            let m = index.names[i].as_str();
            (
                i,
                ds.iter()
                    .filter(|d| of(d).as_deref() == Some(m))
                    .cloned()
                    .collect(),
            )
        })
        .collect()
}

#[cfg(test)]
fn std_unchecked_in(
    db: &Db,
    root: &FileId,
    m: &str,
    judge: Option<&Judge>,
    checks: Checks,
) -> Vec<Diag> {
    let loaded = match db.set::<Source>(root.clone(), format!("use {m}\n").into()) {
        Ok(()) => crate::front::load(db, root),
        Err(e) => return vec![Diag::internal(&e)],
    };
    let d = match db.get::<linked::Declared>(root) {
        Ok(d) => d.0,
        Err(e) => return vec![Diag::internal(&e)],
    };
    let at = (d.module_names.iter())
        .position(|n| n == m)
        .map(decls::ModId);
    let build = Build::program(judge.cloned(), checks);
    let keyed = linked::DbKeyed::program(db, root, &build);
    let values = keyed.values();
    let scope = linked::Scope::Program(root.clone());
    let fns = (d.fns.ids())
        .filter(|&id| at == Some(d.f(id).module))
        .collect();
    let said = match said_alone(db, (&scope, &build), &*d, &*d, &keyed, fns) {
        Ok(said) => said,
        Err(e) => return vec![Diag::internal(&e)],
    };
    let mut t = checker(
        &d,
        &loaded,
        crate::check::Answers {
            consts: &values,
            keyed: &keyed,
        },
        build,
        &check::Ids::default(),
        Some(crate::Seed { top: &d.statements }),
    )
    .finish();
    t.msgs.extend(check::top_decided(&keyed, &t.typed.calls));
    let ds = (staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(staged(Stage::Check, &t.msgs, &loaded, &[]))
        .chain(staged(Stage::Check, &said, &loaded, &[]));
    let own = |d: &Diag| {
        d.at.as_ref()
            .map(|a| a.file.as_str())
            .or(d.module.as_deref())
            == Some(m)
    };
    ds.filter(own).collect()
}

/// A linked program, its ownership decided, as canonical IR: the one way a program's and a
/// constant's builds reach the engine and the C++. Link's messages stop it, then, with
/// `events`, the semantic events are added, and what canonicalizing says stops it too.
pub(crate) fn canonical(
    names: &dyn cpl_next_decls::views::Names,
    items: &dyn cpl_next_decls::views::Items,
    prog: &mut inst::Program,
    events: bool,
) -> Result<Vec<ir::Func<cpl_next_ir::prog::CTy>>, Vec<diag::Msg>> {
    if events && prog.errors.is_empty() {
        inst::add_events(
            prog,
            &inputs::LinkView::new(items, names, &Default::default()),
        );
    }
    if !prog.errors.is_empty() {
        return Err(prog.errors.clone());
    }
    let canon = inst::canonicalize(prog, &cpl_next_own::expand_calls)?;
    if !prog.errors.is_empty() {
        return Err(prog.errors.clone());
    }
    Ok(canon)
}

/// `events` adds the semantic events to the program, for both the interpreter and the C++.
pub(crate) fn compile(
    db: &Db,
    root: &FileId,
    events: bool,
    build: &Build,
) -> Result<Compiled, Vec<Diag>> {
    let mut f = front(db, root, build, Some(events)).map_err(|e| vec![Diag::internal(&e)])?;
    let Some((mut prog, own, _)) = back(&mut f) else {
        return Err(f.diags);
    };
    f.diags.extend(own);
    f.diags.sort_by_key(|d| d.stage);
    if !f.diags.is_empty() {
        return Err(f.diags);
    }
    let link = |es: &[diag::Msg]| -> Vec<Diag> {
        (es.iter())
            .map(|e| Diag::new(Stage::Link, e, &f.loaded))
            .collect()
    };
    let canon = canonical(&*f.d, &*f.d, &mut prog, events).map_err(|es| link(&es))?;
    let (opt, proved) = cpl_next_opt::optimize(&canon, &prog);
    {
        use cpl_next_ir::verify::{accounted, instances, Stage};
        let g = prog.globals.len();
        let mut bad = instances(&canon, Stage::Canonical, g);
        bad.extend(instances(&opt, Stage::Optimized, g));
        bad.extend(
            (canon.iter().zip(&opt).enumerate())
                .flat_map(|(i, (c, o))| accounted(i, c, o, &proved))
                .map(diag::Msg::internal),
        );
        if !bad.is_empty() {
            return Err(link(&bad));
        }
    }
    let lines = (prog.origins.iter())
        .map(|o| f.loaded.program_line(o))
        .collect();
    let items: &dyn cpl_next_decls::views::Items = &*f.d;
    Ok(Compiled {
        tables: tables(&prog, items),
        prog,
        lines,
        canon,
        opt,
        proved,
        limits: Limits::of(build.judge.as_ref()),
    })
}

/// An item a program can name, as hover and definition show it (contract 9), read through the
/// Scope and Signatures views.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The module it is declared in.
    pub module: String,
    /// Where its declaration is in that module's text.
    pub span: cpl_diag::Span,
    /// The 1-based line its declaration starts on.
    pub line: u32,
    /// Its first line past any decorators, as written, less a trailing `:`:
    /// `fn twice(n: Int) -> Int`.
    pub head: String,
    /// The `///` comment above it, past its decorators.
    pub doc: Option<String>,
    /// Whether it is a fn, so `head` is its signature.
    pub function: bool,
}

/// The item whose declaration starts at `at`.
fn item_of(f: &Front, at: &SourceId, function: bool) -> Item {
    let text = f.loaded.text_of(at);
    let span = text.span(at);
    let (line, col) = text.line_col(span.start);
    let from = (span.start + 1 - col) as usize;
    let head = (text.text[from..].lines())
        .find(|l| !l.trim_start().starts_with('@'))
        .unwrap_or("")
        .trim_end()
        .trim_end_matches(':')
        .to_string();
    let doc = cpl_next_syntax::doc::doc_above(&text.text, span.start as usize);
    Item {
        module: text.name.clone(),
        span,
        line,
        head,
        doc: (!doc.is_empty()).then_some(doc),
        function,
    }
}

fn item_start(item: &ItemId) -> SourceId {
    item.at(cpl_diag::Span::new(0, 0))
}

/// Each name the program's module scope gives an item with a declaration, and that item.
pub(crate) fn items(f: &Front) -> HashMap<String, Item> {
    use cpl_next_decls::views::TypeTables;
    let declared = |named: decls::Named| -> Option<SourceId> {
        Some(match named {
            decls::Named::Fn(id) => f.d.f(id).span.clone(),
            decls::Named::Struct(id) => item_start(&f.d.s(id).item),
            decls::Named::Alias(id) => f.d.alias(id).at.clone(),
            decls::Named::Const(id) => item_start(&f.d.consts[id].item),
            _ => return None,
        })
    };
    let program = f.d.program;
    (f.d.views[program.0].iter())
        .filter_map(|(name, x)| {
            let at = declared(*x)?;
            let function = matches!(x, decls::Named::Fn(_));
            Some((f.d.text(*name).to_string(), item_of(f, &at, function)))
        })
        .collect()
}

/// An expression of the program's own text, by its span, and its type.
pub(crate) struct TypedAt {
    pub(crate) span: cpl_diag::Span,
    ty: ty::Ty,
    /// The type parameters in scope where it is.
    generics: Vec<cpl_next_decls::sym::Sym>,
}

/// Each expression the program's own text holds.
pub(crate) fn types(f: &Front) -> Vec<TypedAt> {
    use cpl_next_decls::views::Items;
    let mut out = Vec::new();
    // A typed expression's span is from the start of the item it is in.
    let mut add = |item: &ItemId, generics: &[cpl_next_decls::sym::Sym], e: &check::TExpr| {
        let at = item.at(e.span);
        out.push(TypedAt {
            span: f.loaded.text_of(&at).span(&at),
            ty: e.ty.clone(),
            generics: generics.to_vec(),
        });
    };
    let ours = |item: &ItemId| (*item.module == *modules::PROGRAM).then(|| item.clone());
    // Each run of top-level statements follows the `Item` naming the item it is from.
    let mut item = None;
    for s in f.t.stmts() {
        match (s, &item) {
            (check::TStmt::Item(it), _) => item = ours(it),
            (s, Some(it)) => s.each(&mut |e| add(it, &[], e)),
            _ => {}
        }
    }
    for (id, a) in &f.fn_bodies {
        let fd = Items::f(&*f.d, *id);
        if let Some(it) = ours(&fd.span.item) {
            a.typed.body.each(&mut |e| add(&it, &fd.generics, e));
        }
    }
    out
}

/// The type of an expression, as tools read it (contract 9): it names no std type, since
/// std's types are ordinary declarations a tool reaches through [`Type::decl`].
#[derive(Clone, Copy)]
pub struct Type<'s> {
    front: &'s Front,
    ty: &'s ty::Ty,
    generics: &'s [cpl_next_decls::sym::Sym],
}

impl<'s> Type<'s> {
    pub(crate) fn new(front: &'s Front, at: &'s TypedAt) -> Type<'s> {
        Type {
            front,
            ty: &at.ty,
            generics: &at.generics,
        }
    }

    /// What it is past a lend, which a value's type does not show.
    fn shown(&self) -> &'s ty::Ty {
        let mut ty = self.ty;
        while let ty::Ty::Lent(inner) = ty {
            ty = inner;
        }
        ty
    }

    /// As a diagnostic writes it.
    pub fn text(&self) -> String {
        let f = self.front;
        check::show_ty(
            &*f.d,
            f.d.roles.option,
            &f.domains,
            self.generics,
            &|t| t.clone(),
            self.ty,
        )
    }

    /// An integer's ends, `None` where it has none the checker knows.
    pub fn range(&self) -> Option<(Option<i64>, Option<i64>)> {
        match self.shown() {
            ty::Ty::Range(lo, hi) => Some((Some(*lo), Some(*hi))),
            ty::Ty::Int | ty::Ty::RangeOf(_) | ty::Ty::AnyRange(_) | ty::Ty::RangeTo(..) => {
                Some((None, None))
            }
            _ => None,
        }
    }

    /// The domain it is a position of, by name.
    pub fn domain(&self) -> Option<&'s str> {
        match self.shown() {
            ty::Ty::Dom(d) => (self.front.domains.get(d)).map(|d| d.name.as_str()),
            _ => None,
        }
    }

    /// The struct or enum it is an instance of.
    pub fn decl(&self) -> Option<Item> {
        use cpl_next_decls::views::Items;
        match self.shown() {
            ty::Ty::Struct(id, ..) => {
                let s = Items::s(&*self.front.d, *id);
                Some(item_of(self.front, &item_start(&s.item), false))
            }
            _ => None,
        }
    }

    /// Whether it implements the trait the program's scope names `name`, as the checker's
    /// impl lookup answers (the Signatures view).
    pub fn implements(&self, name: &str) -> bool {
        use cpl_next_decls::views::Names;
        let d = &*self.front.d;
        match d.syms.get(name).and_then(|s| Names::named(d, d.program, s)) {
            Some(decls::Named::Trait(tr)) => decls::Impls::of(d).has_impl(self.shown(), tr),
            _ => false,
        }
    }

    /// What a `.` after a value of this type can name: its fields, its own fns, and the fns of
    /// each impl the checker's lookup finds for it, by name.
    pub fn members(&self) -> Vec<(String, Item)> {
        use cpl_next_decls::views::Items;
        let (f, ty) = (self.front, self.shown());
        let mut out = Vec::new();
        let fn_item = |id| item_of(f, &Items::f(&*f.d, id).span, true);
        if let ty::Ty::Struct(id, ..) = ty {
            let s = Items::s(&*f.d, *id);
            for ((name, _), at) in s.fields.iter().zip(&s.field_at) {
                out.push((f.d.text(*name).to_string(), item_of(f, at, false)));
            }
            out.extend(
                s.methods
                    .iter()
                    .map(|(name, id)| (f.d.text(*name).to_string(), fn_item(*id))),
            );
        }
        for im in f.d.impls.iter() {
            if !im.replaced
                && decls::Impls::of(&*f.d).impl_args(im, ty).is_some()
                && decls::Impls::of(&*f.d).has_impl(ty, im.trait_.tr)
            {
                out.extend(
                    im.methods
                        .iter()
                        .map(|(name, id)| (f.d.text(*name).to_string(), fn_item(*id))),
                );
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out.dedup_by(|a, b| a.0 == b.0);
        out
    }

    /// That declaration's type arguments.
    pub fn args(&self) -> Vec<Type<'s>> {
        match self.shown() {
            ty::Ty::Struct(_, args, _) => (args.iter()).map(|ty| Type { ty, ..*self }).collect(),
            _ => Vec::new(),
        }
    }
}

/// One unit of the program (contract 3): a fn it declares, or one of its top-level statements.
#[derive(Debug)]
pub struct Unit {
    /// The fn's name; `None` for a statement.
    pub name: Option<String>,
    /// Where it is in the program's text.
    pub span: cpl_diag::Span,
    /// The diagnostics placed in it.
    pub diags: Vec<Diag>,
    /// How many of its expressions the checker could not type (error nodes).
    pub untyped: usize,
    /// Whether lowering made its code: a fn's own function, a statement's part of `main`.
    pub lowered: bool,
}

/// `b` as `--dump-own` prints it: the fn and instance, the binding, its frozen and lent places,
/// each named by its variable (`$` and an index for a temp) and then its path.
fn bound_line(p: &inst::Program, globals: &[String], b: &own::Bound) -> String {
    let f = &p.insts[b.inst];
    let place = |pl: &own::Pl| {
        let mut out = match pl.root {
            own::Root::Local(l) => match f.names.get(l) {
                Some(n) if !n.is_empty() => n.clone(),
                _ => format!("${l}"),
            },
            own::Root::Global(g) => (globals.get(g).cloned()).unwrap_or_else(|| format!("$g{g}")),
        };
        for s in &pl.path {
            match s {
                own::Step::Field(k) => out.push_str(&format!(".{k}")),
                own::Step::Key(k) => out.push_str(&format!("[{k}]")),
                own::Step::At(r) => out.push_str(&format!("[{r:?}]")),
            }
        }
        out
    };
    let all = |ps: &[own::Pl]| ps.iter().map(place).collect::<Vec<_>>().join(", ");
    let local = place(&own::Pl {
        root: b.local,
        path: Vec::new(),
    });
    let (fr, le) = (all(&b.frozen), all(&b.lent));
    format!("{}#{} {local}: frozen [{fr}] lent [{le}]\n", f.name, b.inst)
}

/// What `compile` checks and lowers, unit by unit, and every diagnostic: the editor's view of a
/// program that need not compile.
pub(crate) fn units(
    db: &Db,
    root: &FileId,
    judge: Option<&Judge>,
    checks: Checks,
) -> (Vec<Unit>, Vec<Diag>) {
    let mut f = match front(
        db,
        root,
        &Build::program(judge.cloned(), checks),
        Some(false),
    ) {
        Ok(f) => f,
        Err(e) => return (Vec::new(), vec![Diag::internal(&e)]),
    };
    if let Some((_, own, _)) = back(&mut f) {
        f.diags.extend(own);
        f.diags.sort_by_key(|d| d.stage);
    }
    let fns = f.d.fns.ids().filter(|id| {
        let fd = f.d.f(*id);
        // A derived impl's methods are made, not written: they are the struct's.
        let derived = matches!(fd.owner, Some(decls::Owner::Impl(i)) if f.d.impls[i].derived);
        f.d.of_program(fd.module) && !derived && fd.intrinsic.is_none() && !fd.bodiless()
    });
    let fns = fns.map(|id| {
        let fd = f.d.f(id);
        let k = ir::FuncKey::Decl(id);
        let lowered =
            f.top.funcs.iter().any(|w| w.key == k) || f.written.iter().any(|w| w.key == k);
        (Some(fd.name.clone()), fn_extent(db, &fd.span), lowered)
    });
    let statements = (f.d.statements.iter())
        .filter_map(|id| {
            Some((
                id.clone(),
                cpl_next_decls::views::Bodies::item(&f.loaded, id)?,
            ))
        })
        .map(|(off, s)| {
            let span = off.at(cpl_next_syntax::ast::AstNode::syntax(&s).span());
            (
                None,
                span,
                f.top.funcs.iter().any(|w| w.key == ir::FuncKey::Main),
            )
        });
    let units = (fns.chain(statements))
        .map(|(name, span, lowered)| {
            let module = f.loaded.text_of(&span);
            let mut local = module.span(&span);
            // A statement owns its line's end, where what it is missing is said.
            let at_end = module.text.as_bytes().get(local.end as usize);
            if name.is_none() && at_end == Some(&b'\n') {
                local.end += 1;
            }
            let diags = (f.diags.iter())
                .filter(|d| {
                    (d.at.as_ref())
                        .is_some_and(|a| a.file == modules::PROGRAM && overlaps(a.span, local))
                })
                .cloned()
                .collect();
            Unit {
                name,
                span: local,
                diags,
                untyped: (f.top.funcs.iter().chain(&f.written))
                    .flat_map(ir::untyped_sites)
                    .filter(|u| overlaps_in(u, &span))
                    .count(),
                lowered,
            }
        })
        .collect();
    (units, f.diags)
}

impl Compiled {
    /// The instances holding an error type (`cpl_next_ir::verify::error_typed`).
    pub fn error_typed(&self) -> Vec<String> {
        let callees = cpl_next_ir::verify::callees(&self.prog.insts);
        cpl_next_ir::verify::error_typed(&self.prog.insts, &callees, self.prog.globals.len())
    }

    /// Runs on the engine, the one evaluator, on the calling thread.
    pub fn run(&self, input: &str) -> Outcome {
        self.run_on(self.input(input))
    }

    /// Runs `input` on the engine, on the calling thread.
    pub fn run_on(&self, input: RunInput) -> Outcome {
        cpl_next_engine::run(&self.prog, &self.opt, input)
    }

    /// A run that reads `from` as the program reads and writes `to` as it flushes, under the
    /// limits of the judge the program was built for: a terminal, a pipe or an interactor.
    pub fn streamed(
        &self,
        from: Box<dyn std::io::Read + Send>,
        to: Box<dyn std::io::Write + Send>,
    ) -> RunInput {
        RunInput {
            io: Io::Stream(from),
            limits: self.limits,
            out: Some(to),
        }
    }

    /// A run of all of `input` under the limits of the judge the program was built for.
    pub fn input(&self, input: &str) -> RunInput {
        RunInput {
            limits: self.limits,
            ..RunInput::fixed(input)
        }
    }

    /// The program and fns the reference interpreter runs in `form`; only a test runs it.
    pub fn form(&self, form: Form) -> (&inst::Program, &[ir::Func<inst::CTy>]) {
        match form {
            Form::Raw => (&self.prog, &self.prog.insts),
            Form::Canonical => (&self.prog, &self.canon),
        }
    }

    /// The line of the user's file origin `o` is on; 0 for none.
    pub fn line(&self, o: u32) -> u32 {
        (o as usize).checked_sub(1).map_or(0, |i| self.lines[i])
    }

    /// What a trap writes to stderr: its code, line and message, then its call stack.
    pub fn said(&self, t: &Trap) -> String {
        let mut s = format!(
            "trap: {}: line {}: {}\n",
            t.code(),
            self.line(t.origin),
            t.msg
        );
        let stack = cpl_next_ir::run::call_stack(&self.prog.insts, t.calls.iter().copied(), |o| {
            self.line(o)
        });
        if stack.len() > 1 {
            s += &format!("call stack: {}\n", stack.join(" <- "));
        }
        s
    }

    pub fn cpp(&self) -> String {
        cpp::emit(&self.prog, &self.opt, &self.lines, &self.limits)
    }

    /// Each form's code, the program's tables, what a run may use and the C++, in one fixed
    /// order: two programs whose text agrees run alike on any input.
    pub fn emitted(&self) -> String {
        let p = &self.prog;
        [
            format!("{:?}\n{:?}\n{:?}\n", p.insts, self.canon, self.opt),
            self.tables.clone(),
            format!(
                "{} {:?}\n{:?}\n{:?}\n",
                p.main, p.globals, p.origins, p.errors
            ),
            format!("{:?}\n{:?}\n", self.lines, self.limits),
            self.cpp(),
        ]
        .concat()
    }

    /// Every `@fast` fn runs its CP body instead of its op, which is what the fn means; the
    /// op is only a faster way to compute it, and `fast_ops_agree_with_their_bodies` holds
    /// the two together.
    pub fn without_fast(&mut self) {
        for f in (self.prog.insts.iter_mut())
            .chain(&mut self.canon)
            .chain(&mut self.opt)
        {
            f.fast = None;
        }
    }

    /// The checks optimized IR leaves out, each with the facts' reason being its site.
    pub fn proved(&self) -> &[cpl_next_ir::ir::Proved] {
        &self.proved
    }
}

#[cfg(test)]
mod tests;
