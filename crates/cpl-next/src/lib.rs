//! The new pipeline: declarations, typed tree, ownership, generic IR, whole-program link,
//! canonical IR, a reference interpreter and a C++ emitter.
//!
//! It accepts a small part of the language and refuses the rest: a diagnostic with no
//! code from `cpl-diag` is a refusal, not a verdict on the program. Nothing shipped depends on this crate: it is run by its own tests
//! until it accepts every program, and the landing that switches `cpl` to it deletes
//! what it replaces.

mod consts;
pub mod facade;
pub mod interact;
pub mod linked;
pub mod trace;

use cpl_contract::FileId;
use cpl_next_check as check;
use cpl_next_cpp as cpp;
use cpl_next_db::db::{Db, DbError};
use cpl_next_db::items::Source;
use cpl_next_decls::views::MarkSearches;
use cpl_next_decls::{decls, diag, modules};
use cpl_next_ir::build::{Build, Checks, Judge};
use cpl_next_ir::ids::{ItemId, SourceId};
use cpl_next_ir::run::{Io, Limits, RunInput};
use cpl_next_ir::{ir, ty};
use cpl_next_link as inst;
use cpl_next_lower as lower;
use cpl_next_own as own;
use diag::kind_of;
pub use diag::Kind;
pub use diag::Unbuilt;
pub use modules::Roots;
use std::collections::HashMap;
use std::path::PathBuf;

pub use cpl_next_ir::run::{Outcome, Trap};

pub use cpl_next_ir::msg::Stage;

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
        .get::<cpl_next_db::items::ItemOf>(&at.item)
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
    proved: Vec<cpl_next_ir::facts::Proved>,
    /// What a run may use, from the snapshot's judge.
    limits: Limits,
}

/// Every layer through lowering, each run whatever an earlier one found (contracts 1-3).
pub(crate) struct Front {
    loaded: modules::Loaded,
    /// What the parser could not read; a later layer says nothing there.
    rejected: Vec<SourceId>,
    d: std::sync::Arc<decls::Decls>,
    t: std::sync::Arc<check::Typed>,
    g: lower::Generic,
    /// Each program fn's body, answered alone, and the domains the top level and they declare.
    fn_bodies: Vec<(ty::FnId, std::sync::Arc<check::BodyAnswer>)>,
    domains: check::Domains,
    diags: Vec<Diag>,
    /// The program linked, where it checked clean and the caller asked for it.
    linked: Option<inst::Program>,
}

/// What link reaches that the program's lowering did not make: the instances of fns walking a
/// type parameter's fields (R08.2.13), and the bodies and context copies only those reach, each
/// checked, lowered and marked when link first reaches it.
/// A fn and the type arguments an instance of it is asked at.
type Asked = (ty::FnId, Vec<ty::Ty>);
/// A body lowered alone from its answer, by its query; `None` where there is none to lower.
type Lowering = Option<Arc<lower::Lowered>>;
use std::sync::Arc;

struct Demanded<'a> {
    /// A library const's answer, checked alone (`const_value`).
    konst: &'a dyn Fn(cpl_next_ir::ids::ItemNo) -> Option<std::sync::Arc<check::ConstAnswer>>,
    /// A fn's own body, checked alone (`body`), and a context copy, checked alone from its ask.
    body: &'a dyn Fn(ty::FnId) -> Option<std::sync::Arc<check::BodyAnswer>>,
    copy: &'a dyn Fn(&check::CopyAsk) -> Option<check::BodyAnswer>,
    /// A fields-walking fn's instance, checked alone, given the instances reaching it.
    instance: &'a dyn Fn(
        &check::BodyKey,
        &[ty::Ty],
        &[Asked],
    ) -> Option<std::sync::Arc<check::InstanceAnswer>>,
    /// Each instance's answer, and the instance whose body asked for it: the chain a growth
    /// is said along.
    answers: std::cell::RefCell<HashMap<Asked, Option<(Arc<check::InstanceAnswer>, Lowering)>>>,
    asker: std::cell::RefCell<HashMap<Asked, Asked>>,
    /// The context copies the answers so far ask for; `None` once answered.
    asks: std::cell::RefCell<HashMap<(ty::FnId, u64), check::CopyAsk>>,
    copied: std::cell::RefCell<std::collections::HashSet<(ty::FnId, u64)>>,
    /// The keyed answers what is said of a fn beyond its body reads, and the fns said so far:
    /// each fn once, and the `@reject`s a generic call decides once.
    keyed: &'a dyn check::Keyed,
    diagnosed: std::cell::RefCell<std::collections::HashSet<ty::FnId>>,
    decided: std::cell::RefCell<std::collections::HashSet<ty::FnId>>,
    items: &'a dyn cpl_next_decls::views::Signatures,
    names: &'a dyn cpl_next_decls::views::Names,
    facts: &'a dyn cpl_next_decls::views::FnFacts,
    lines: &'a dyn cpl_next_decls::views::Lines,
    rows: Vec<check::Local>,
    checks: Checks,
    /// What each fn lends its callers, from its own body marked (`lends`).
    lends: &'a dyn own::LendSigs,
    lowered: &'a dyn Fn(ty::FnId) -> Option<std::sync::Arc<lower::Lowered>>,
    lowered_instance: &'a dyn Fn(&check::BodyKey, &[ty::Ty], &[Asked]) -> Lowering,
    lowered_const: &'a dyn Fn(cpl_next_ir::ids::ItemNo) -> Lowering,
    /// The bodies given to link so far, each given once.
    given: std::cell::RefCell<std::collections::HashSet<ir::FuncKey>>,
    /// The globals' types as lowered, and as the top level's marks left them; which are `var`s.
    tys: Vec<ty::Ty>,
    marked: std::cell::RefCell<Vec<ty::Ty>>,
    mutable: Vec<bool>,
    lambdas: std::cell::RefCell<HashMap<ty::LambdaId, check::LambdaInfo>>,
    /// Each instance made, by its copy's key: its fn and type arguments, the chain a growth
    /// through the instances asking for it is said along.
    chain: std::cell::RefCell<HashMap<ir::FuncKey, (ty::FnId, Vec<ty::Ty>)>>,
    /// What checking and lowering them said, and the bodies made.
    said: std::cell::RefCell<(Vec<diag::Msg>, Vec<diag::Msg>)>,
    made: std::cell::RefCell<Vec<ir::Func<ty::Ty>>>,
    /// The domains each body made so far declares, lowered, by the body's key.
    domains: std::cell::RefCell<HashMap<ir::FuncKey, Vec<(ty::DomId, cpl_next_ir::whole::Dom)>>>,
    /// What every body so far gives sets: the program's check's, then each answer's, taken once
    /// by the key of the answer that gave it.
    adds: std::cell::RefCell<ty::SetAdds>,
    adds_from: std::cell::RefCell<std::collections::HashSet<ir::FuncKey>>,
}

/// The keyed answers link asks for, each checked alone: a library const's, a fn's body, a
/// context copy's, and a fields-walking fn's instance given the instances reaching it.
pub(crate) struct Asks<'a> {
    pub(crate) konst:
        &'a dyn Fn(cpl_next_ir::ids::ItemNo) -> Option<std::sync::Arc<check::ConstAnswer>>,
    pub(crate) body: &'a dyn Fn(ty::FnId) -> Option<std::sync::Arc<check::BodyAnswer>>,
    pub(crate) lends: &'a dyn own::LendSigs,
    /// A fn's own body lowered alone from its `body` answer (`lowered`).
    pub(crate) lowered: &'a dyn Fn(ty::FnId) -> Option<std::sync::Arc<lower::Lowered>>,
    /// The copy a fields-walking fn's instance made, lowered alone (`lowered_instance`).
    pub(crate) lowered_instance: &'a dyn Fn(&check::BodyKey, &[ty::Ty], &[Asked]) -> Lowering,
    /// A library const's initializer, lowered alone (`lowered_const`).
    pub(crate) lowered_const: &'a dyn Fn(cpl_next_ir::ids::ItemNo) -> Lowering,
    pub(crate) copy: &'a dyn Fn(&check::CopyAsk) -> Option<check::BodyAnswer>,
    pub(crate) instance: &'a dyn Fn(
        &check::BodyKey,
        &[ty::Ty],
        &[Asked],
    ) -> Option<std::sync::Arc<check::InstanceAnswer>>,
}

impl<'a> Demanded<'a> {
    /// What link asks for of the program whose top level checked as `t` and lowered as `g`:
    /// `g`'s bodies and globals marked, and each context copy the top level made said.
    pub(crate) fn new(
        asks: Asks<'a>,
        keyed: &'a dyn check::Keyed,
        items: &'a dyn cpl_next_decls::views::Signatures,
        names: &'a dyn cpl_next_decls::views::Names,
        facts: &'a dyn cpl_next_decls::views::FnFacts,
        lines: &'a dyn cpl_next_decls::views::Lines,
        t: &check::Typed,
        g: &mut lower::Generic,
    ) -> Self {
        let demand = Demanded {
            konst: asks.konst,
            body: asks.body,
            copy: asks.copy,
            instance: asks.instance,
            answers: Default::default(),
            asker: Default::default(),
            asks: Default::default(),
            copied: Default::default(),
            keyed,
            diagnosed: Default::default(),
            decided: Default::default(),
            items,
            names,
            facts,
            lines,
            rows: t.globals.clone(),
            checks: t.checks,
            lends: asks.lends,
            lowered: asks.lowered,
            lowered_instance: asks.lowered_instance,
            lowered_const: asks.lowered_const,
            given: Default::default(),
            tys: t.globals.iter().map(|g| g.ty.clone()).collect(),
            marked: Default::default(),
            mutable: g.globals.iter().map(|g| g.row.mutable).collect(),
            lambdas: std::cell::RefCell::new(t.lambdas.clone()),
            chain: Default::default(),
            said: Default::default(),
            domains: Default::default(),
            made: Default::default(),
            adds: std::cell::RefCell::new(t.adds.clone()),
            adds_from: Default::default(),
        };
        demand.mark_program(&mut g.funcs, &mut g.globals);
        demand.ask(&t.copies);
        demand
    }
}

impl Demanded<'_> {
    /// What `lower` lowers, given the lambdas checked with it, not marked yet: its fns and
    /// lambdas.
    fn raw_by(
        &self,
        lambdas: impl IntoIterator<Item = (ty::LambdaId, check::LambdaInfo)>,
        lower: impl FnOnce(&lower::ItemIn) -> lower::Lowered,
    ) -> Vec<ir::Func<ty::Ty>> {
        let mut all = self.lambdas.borrow_mut();
        all.extend(lambdas);
        let checked = |f: ty::FnId| check::has_body(self.items, f);
        let v = lower::ItemIn {
            items: self.items,
            facts: self.facts,
            lines: self.lines,
            globals: &self.tys,
            rows: &self.rows,
            checked: &checked,
            lambdas: &all,
            checks: self.checks,
        };
        let l = lower(&v);
        drop(all);
        self.said.borrow_mut().1.extend(l.errors);
        l.funcs
    }
    /// One body group lowered (a body and the lambdas it makes), marked against what each fn
    /// it calls lends and the globals as the top level marked them.
    fn marked_in(&self, fs: Vec<ir::Func<ty::Ty>>) -> Vec<ir::Func<ty::Ty>> {
        let mut bodies: HashMap<ir::FuncKey, ir::Func<ty::Ty>> =
            fs.into_iter().map(|f| (f.key.clone(), f)).collect();
        let mut globals = self.marked.borrow().clone();
        lend_marks(
            self.items,
            &mut bodies,
            &mut globals,
            &self.mutable,
            self.lends,
        );
        let mut keys: Vec<ir::FuncKey> = bodies.keys().cloned().collect();
        cpl_next_ir::order::sort_in(&mut keys, self.items);
        let out: Vec<_> = keys.iter().filter_map(|k| bodies.remove(k)).collect();
        self.made.borrow_mut().extend(out.iter().cloned());
        out
    }
}

impl Demanded<'_> {
    /// Answer `k`'s adds joined to the program's, once.
    fn take_adds(&self, k: ir::FuncKey, a: &ty::SetAdds) {
        if !self.adds_from.borrow_mut().insert(k) {
            return;
        }
        fn join<K: std::hash::Hash + Eq + Clone>(
            all: &mut HashMap<K, ty::SetTy>,
            k: &K,
            s: &ty::SetTy,
        ) {
            match (all.get_mut(k), s) {
                (Some(ty::SetTy::Closed(ms)), ty::SetTy::Closed(more)) => {
                    ms.extend(more.iter().cloned())
                }
                (Some(_), _) => {}
                (None, _) => {
                    all.insert(k.clone(), s.clone());
                }
            }
        }
        let mut all = self.adds.borrow_mut();
        a.params
            .iter()
            .for_each(|(k, s)| join(&mut all.params, k, s));
        a.globals
            .iter()
            .for_each(|(k, s)| join(&mut all.globals, k, s));
        all.calls
            .extend(a.calls.iter().map(|(k, c)| (*k, c.clone())));
    }
}

/// The top level's set adds and every body's: a fn gives its own when link first reads them.
impl cpl_next_decls::views::Summaries for Demanded<'_> {
    fn adds(&self, f: ty::FnId, slot: usize) -> Option<ty::SetTy> {
        if let Some(a) = (self.body)(f) {
            self.take_adds(ir::FuncKey::Decl(f), &a.adds);
        }
        self.adds.borrow().params.get(&(f, slot)).cloned()
    }
    fn global_set(&self, g: cpl_next_ir::whole::GlobalId, k: usize) -> Option<ty::SetTy> {
        self.adds.borrow().globals.get(&(g.0, k)).cloned()
    }
    fn added_at(&self, c: ty::AddedId) -> Option<(ty::FnRef, usize)> {
        self.adds.borrow().calls.get(&c).cloned()
    }
}

impl inst::Demand for Demanded<'_> {
    fn instance(
        &self,
        g: ty::FnId,
        targs: &[ty::Ty],
        by: ir::FuncKey,
    ) -> Option<(u64, Vec<ir::Func<ty::Ty>>)> {
        let key = check::body_key(self.items.f(g));
        if !(self.body)(g).is_some_and(|a| a.per_instance) {
            return None;
        }
        let ask: Asked = (g, targs.to_vec());
        let k = |c| ir::FuncKey::Ctx(g, c);
        let known = self.answers.borrow().get(&ask).cloned();
        let a = match known {
            Some(a) => a,
            None => {
                if let Some(d) = self.chain.borrow().get(&by) {
                    self.asker.borrow_mut().insert(ask.clone(), d.clone());
                }
                // Each asker was answered before what it asks, so the chain ends.
                let asker = self.asker.borrow();
                let mut chain = Vec::new();
                let mut up = asker.get(&ask);
                while let Some(d) = up {
                    chain.push(d.clone());
                    up = asker.get(d);
                }
                drop(asker);
                chain.reverse();
                let a = (self.instance)(&key, targs, &chain)
                    .map(|a| (a, (self.lowered_instance)(&key, targs, &chain)));
                self.answers.borrow_mut().insert(ask.clone(), a.clone());
                a
            }
        }?;
        let (a, low) = a;
        self.said.borrow_mut().0.extend(a.msgs.iter().cloned());
        self.ask(&a.copies);
        let c = a.copy?;
        self.take_domains(&k(c), &a.domains);
        self.take_adds(k(c), &a.adds);
        self.chain.borrow_mut().insert(k(c), ask);
        let Some(l) = low else {
            return Some((c, Vec::new()));
        };
        self.said.borrow_mut().1.extend(l.errors.iter().cloned());
        Some((c, self.marked_in(l.funcs.clone())))
    }
    fn domains(&self, k: &ir::FuncKey) -> Vec<(ty::DomId, cpl_next_ir::whole::Dom)> {
        self.domains.borrow().get(k).cloned().unwrap_or_default()
    }
    fn impl_copy(&self, copy: ir::FuncKey, g: ty::FnId) -> Option<ir::FuncKey> {
        let ir::FuncKey::Ctx(t, c) = copy else {
            return None;
        };
        let ask = self.asks.borrow().get(&(t, c)).cloned()?;
        let a = check::impl_ask(self.items, self.names, &ask, g)?;
        self.ask(std::slice::from_ref(&a));
        let (g, c) = a.copy();
        Some(ir::FuncKey::Ctx(g, c))
    }
    fn body(&self, k: ir::FuncKey) -> Vec<ir::Func<ty::Ty>> {
        if !self.given.borrow_mut().insert(k.clone()) {
            return Vec::new();
        }
        self.marked_in(self.raw(k))
    }
}

impl Demanded<'_> {
    /// Marks the top level's lowered bodies and the globals it fills.
    fn mark_program(
        &self,
        funcs: &mut HashMap<ir::FuncKey, ir::Func<ty::Ty>>,
        globals: &mut [ir::GlobalDecl<ty::Ty>],
    ) {
        let mut tys: Vec<ty::Ty> = globals.iter().map(|g| g.ty.clone()).collect();
        lend_marks(self.items, funcs, &mut tys, &self.mutable, self.lends);
        for (g, t) in globals.iter_mut().zip(&tys) {
            g.ty = t.clone();
        }
        *self.given.borrow_mut() = funcs.keys().cloned().collect();
        *self.marked.borrow_mut() = tys;
    }
    /// Body `k` answered and lowered, not marked yet, with what its answer says said.
    fn raw(&self, k: ir::FuncKey) -> Vec<ir::Func<ty::Ty>> {
        let (g, a) = match k {
            ir::FuncKey::Decl(g) => (g, (self.body)(g)),
            ir::FuncKey::Ctx(g, c) => {
                let ask = (self.asks.borrow().get(&(g, c)).cloned())
                    .filter(|_| self.copied.borrow_mut().insert((g, c)));
                (
                    g,
                    ask.and_then(|a| (self.copy)(&a)).map(std::sync::Arc::new),
                )
            }
            ir::FuncKey::Const(c) => {
                let (Some(a), Some(l)) = ((self.konst)(c), (self.lowered_const)(c)) else {
                    return Vec::new();
                };
                self.take_adds(k.clone(), &a.adds);
                self.said.borrow_mut().1.extend(l.errors.iter().cloned());
                return l.funcs.clone();
            }
            _ => return Vec::new(),
        };
        let Some(a) = a else {
            return Vec::new();
        };
        self.say(a.msgs.iter().cloned());
        self.diagnose(g, &a.typed);
        self.ask(&a.copies);
        self.take_adds(k.clone(), &a.adds);
        self.take_domains(&k, &a.domains);
        if let ir::FuncKey::Decl(g) = k {
            let Some(l) = (self.lowered)(g) else {
                return Vec::new();
            };
            self.said.borrow_mut().1.extend(l.errors.iter().cloned());
            return l.funcs.clone();
        }
        self.raw_by(a.lambdas.clone(), |v| lower::lower_copy(v, k, g, &a.typed))
    }
}

impl Demanded<'_> {
    /// Says each of `ms` not said already: an item's own errors come with each body reaching it.
    fn say(&self, ms: impl IntoIterator<Item = diag::Msg>) {
        let said = &mut self.said.borrow_mut().0;
        for m in ms {
            if !said.contains(&m) {
                said.push(m);
            }
        }
    }
    /// Says what is said of fn `g` beyond body `tf`'s own errors: once per fn, and the
    /// `@reject`s its generic calls decide once.
    fn diagnose(&self, g: ty::FnId, tf: &check::TypedFn) {
        if self.diagnosed.borrow_mut().insert(g) {
            self.say(fn_said(self.keyed, self.facts, g));
        }
        let decides = decided(self.keyed, g, tf);
        if !decides.is_empty() && self.decided.borrow_mut().insert(g) {
            self.say(decides);
        }
    }
    /// Keeps the domains an answer declares, lowered, for link.
    fn take_domains(&self, k: &ir::FuncKey, ds: &[(ty::DomId, check::DomInfo)]) {
        let lowered = ds
            .iter()
            .map(|(i, x)| (i.clone(), lower::lowered_dom(self.items, i, x)));
        self.domains
            .borrow_mut()
            .insert(k.clone(), lowered.collect());
    }
    /// Keeps each context copy `copies` asks for until link asks for its body.
    fn ask(&self, copies: &[check::CopyAsk]) {
        let mut asks = self.asks.borrow_mut();
        for c in copies {
            asks.entry(c.copy()).or_insert_with(|| c.clone());
        }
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
    own::lend_marks(d, funcs, globals, mutable, sigs)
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
pub(crate) fn roots(fns: &HashMap<ir::FuncKey, ir::Func<ty::Ty>>, globals: usize) -> inst::Roots {
    inst::Roots {
        fns: fns.keys().cloned().collect(),
        globals: (0..globals).map(cpl_next_ir::whole::GlobalId).collect(),
    }
}

/// Link, then ownership on the linked instances (contract 4), where the program checked clean:
/// the program, its copies settled, and ownership's diagnostics.
fn back(f: &mut Front) -> Option<(inst::Program, Vec<Diag>, own::Owned)> {
    let mut prog = f.linked.take()?;
    let d = &*f.d;
    let fns = &f.g.funcs;
    let mut owned = own::after(d, &mut prog, fns);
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
    let loaded = modules::load(db, root);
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
    let values = consts::Evaluator::new(&d, &loaded, &keyed);
    let t = db.get::<linked::Top>(&(root.clone(), build.clone()))?.0;
    out.extend(diags(Stage::Check, &t.errors));
    let top_decided = check::top_decided(&keyed, &t.calls);
    out.extend(diags(Stage::Check, &top_decided));
    let mut g = lower::lower(&d, &t, &values, &loaded);
    out.extend(diags(Stage::Lower, &g.errors));
    let konst = |c| keyed.const_answer(c);
    let body = |f| keyed.body_answer(build, f);
    let lowered = |f| keyed.lowered_answer(build, f);
    let lowered_instance = |k: &check::BodyKey, ts: &[ty::Ty], chain: &[Asked]| {
        keyed.lowered_instance(build, k, ts, chain)
    };
    let lowered_const = |c| keyed.lowered_const(c);
    let copy = |a: &check::CopyAsk| keyed.copy_answer(build, a);
    let instance = |k: &check::BodyKey, ts: &[ty::Ty], chain: &[Asked]| {
        keyed.instance_answer(build, k, ts, chain)
    };
    let lends = keyed.lends();
    let asks = Asks {
        konst: &konst,
        body: &body,
        lends: &lends,
        lowered: &lowered,
        lowered_instance: &lowered_instance,
        lowered_const: &lowered_const,
        copy: &copy,
        instance: &instance,
    };
    let demand = Demanded::new(asks, &keyed, &*d, &*d, &*d, &loaded, &t, &mut g);
    // Each body of the program's own fns and of the library fns a mark search traces is answered
    // and said, linked or not.
    let mut fn_bodies = Vec::new();
    for id in d.fns.ids() {
        let program = d.of_program(d.f(id).module) || MarkSearches::traces(&*d, id);
        if !program || !answered_alone(&*d, id) {
            continue;
        }
        if let Some(a) = body(id) {
            inst::Demand::body(&demand, ir::FuncKey::Decl(id));
            fn_bodies.push((id, a));
        }
    }
    let made = |demand: &Demanded| demand.made.take().into_iter().map(|f| (f.key.clone(), f));
    g.funcs.extend(made(&demand));
    let (checked, lowered) = demand.said.take();
    out.extend(diags(Stage::Check, &checked));
    out.extend(diags(Stage::Lower, &lowered));
    let clean = loaded.errors.is_empty() && t.errors.is_empty() && d.errors.is_empty();
    let clean = clean && top_decided.is_empty();
    let clean = clean && checked.is_empty() && lowered.is_empty();
    // The domains the top level declares; link adds each body's as it reaches it.
    let top_doms = lower::lowered_doms(&*d, &t.domains);
    let linked = match link {
        Some(events) if clean => {
            let v = inst::Inputs {
                items: &*d,
                names: &*d,
                marks: &*d,
                fns: &g.funcs,
                demand: &demand,
                sums: &demand,
                structs: &|s| lower::fields(&*d, &values, s),
                globals: &g.globals,
                domains: &top_doms,
            };
            let prog = inst::link(v, &roots(&g.funcs, g.globals.len()), events);
            g.funcs.extend(made(&demand));
            let (checked, lowered) = demand.said.take();
            out.extend(diags(Stage::Check, &checked));
            out.extend(diags(Stage::Lower, &lowered));
            (checked.is_empty() && lowered.is_empty()).then_some(prog)
        }
        _ => None,
    };
    let mut domains = t.domains.clone();
    for (_, a) in &fn_bodies {
        domains.extend(a.domains.iter().cloned());
    }
    Ok(Front {
        loaded,
        rejected,
        d,
        t,
        g,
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
    let groups = match db.get::<modules::StdComponents>(&()) {
        Ok(x) => x,
        Err(e) => return vec![(modules::STD.into(), vec![Diag::internal(&e)])],
    };
    let index = match db.get::<modules::StdIndexed>(&()) {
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
    let index = match db.get::<modules::StdIndexed>(&()) {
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
    let got = (db.get::<modules::StdIndexed>(&()))
        .and_then(|i| Ok((i, db.get::<modules::StdComponents>(&())?)));
    let (index, groups) = match got {
        Ok(x) => x,
        Err(e) => return vec![(0, vec![Diag::internal(&e)])],
    };
    let own: Vec<usize> = (groups[c].modules.iter().copied())
        .filter(|&i| Some(&index.names[i]) != index.prelude_module.as_ref())
        .collect();
    let loaded = modules::load_std(db);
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
    let values = consts::Evaluator::new(&d, &loaded, &keyed);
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
    t.errors.extend(check::top_decided(&keyed, &t.calls));
    let ds: Vec<Diag> = (staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(staged(Stage::Check, &t.errors, &loaded, &[]))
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
        Ok(()) => modules::load(db, root),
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
    let values = consts::Evaluator::new(&d, &loaded, &keyed);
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
    t.errors.extend(check::top_decided(&keyed, &t.calls));
    let ds = (staged(Stage::Decls, &d.errors, &loaded, &[]).into_iter())
        .chain(staged(Stage::Check, &t.errors, &loaded, &[]))
        .chain(staged(Stage::Check, &said, &loaded, &[]));
    let own = |d: &Diag| {
        d.at.as_ref()
            .map(|a| a.file.as_str())
            .or(d.module.as_deref())
            == Some(m)
    };
    ds.filter(own).collect()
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
    if !prog.errors.is_empty() {
        return Err(link(&prog.errors));
    }
    if events {
        inst::add_events(&mut prog, &*f.d, &*f.d);
        if !prog.errors.is_empty() {
            return Err(link(&prog.errors));
        }
    }
    let canon =
        inst::canonicalize(&mut prog, &cpl_next_own::expand_calls).map_err(|es| link(&es))?;
    let (opt, proved) = cpl_next_ir::opt::optimize(&canon, &prog);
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
    for s in &f.t.main {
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
        let lowered = f.g.funcs.contains_key(&ir::FuncKey::Decl(id));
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
            (None, span, f.g.funcs.contains_key(&ir::FuncKey::Main))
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
                untyped: f.g.untyped.iter().filter(|u| overlaps_in(u, &span)).count(),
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
    pub fn proved(&self) -> &[cpl_next_ir::facts::Proved] {
        &self.proved
    }
}

#[cfg(test)]
mod tests;
