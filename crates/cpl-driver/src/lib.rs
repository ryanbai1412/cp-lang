//! The compiler as queries on the database: declarations, typed tree, ownership, generic IR,
//! whole-program link, canonical IR, the reference interpreter and the C++ emitter. `cpl`,
//! `cpl lsp` and the wasm build reach it through `cpl-api`.
//!
//! A diagnostic with no code from `cpl-diag` is a refusal, part of the language not built yet,
//! not a verdict on the program.
mod answered;
mod check_cx;
mod check_only;
mod consts;
mod db_items;
pub(crate) mod docs;
mod dump;
mod found;
mod front;
pub mod host;
mod index;
mod inputs;
pub mod interact;
mod linked;
mod program;
mod runs;
mod said;
mod show;
mod staged;
pub(crate) use found::front;
#[cfg(test)]
pub(crate) use staged::compile;
mod std_said;
mod threads;
pub mod trace;
mod view;

#[cfg(test)]
pub(crate) use std_said::{std_group_unchecked, std_unchecked_by_module};

pub(crate) use crate::check_cx::CheckCx;
use crate::front::items::Source;
use cpl_base::build::{Build, Checks, Judge, RootSet};
use cpl_base::ids::FileId;
use cpl_base::ids::{ItemId, SourceId};
use cpl_check as check;
use cpl_cpp as cpp;
use cpl_db::db::{Db, DbError};
use cpl_ir::ir;
use cpl_ir::run::{Io, Limits, RunInput};
use cpl_items::views::MarkSearches;
use cpl_items::{decls, diag, modules};
use cpl_link as inst;
use cpl_lower as lower;
use cpl_own as own;
use cpl_ty::ty;
use diag::kind_of;
pub use diag::Kind;
pub use diag::Unbuilt;
pub use modules::Roots;
use said::Said;
use std::path::PathBuf;
use view::Unit;

pub use cpl_ir::run::{Outcome, Trap};

pub use cpl_base::msg::Stage;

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

#[derive(Clone, Debug, PartialEq)]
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
    pub notes: Vec<String>,
    /// Spans are of `at.file`, as `at.span` is.
    pub labels: Vec<cpl_diag::Label>,
    pub fixes: Vec<cpl_diag::Fix>,
    /// The text of `at.file`.
    src: Option<std::sync::Arc<str>>,
    /// The compiler line that made it (`file:line`), when a layer made it.
    pub origin: Option<String>,
}

impl Diag {
    /// The query database could not answer: the pipeline is at fault, not the program.
    pub(crate) fn internal(e: &cpl_db::db::DbError) -> Diag {
        Diag {
            stage: Stage::Link,
            kind: Kind::Verdict(cpl_diag::codes::INTERNAL),
            at: None,
            module: None,
            layer: Some("db"),
            message: e.to_string(),
            help: None,
            notes: Vec::new(),
            labels: Vec::new(),
            fixes: Vec::new(),
            src: None,
            origin: None,
        }
    }

    /// The code this diagnostic carries, when it is a verdict.
    pub fn code(&self) -> Option<&'static str> {
        match self.kind {
            Kind::Verdict(c) => Some(c.0),
            Kind::Refusal(_) => None,
        }
    }
    /// Where it sorts among a run's diagnostics: by stage, and an internal one after the verdicts
    /// it may only be a consequence of, so the first diagnostic names the cause.
    fn order(&self) -> (Stage, bool) {
        (self.stage, self.code() == Some(cpl_diag::codes::INTERNAL.0))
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
            notes: self.notes.clone(),
            fixes: self.fixes.clone(),
            ..cpl_diag::msgs::check::NEXT_SAID
                .at(&[&self.message])
                .with_code(code)
                .error(span)
        }
    }

    /// [`cpl_diag::json::line`] as a `cpl-diag/1` record, with the layer, the file, the module,
    /// the refused feature and `text`, the line `Display` prints.
    pub fn json(&self) -> String {
        let lines = cpl_diag::LineIndex::new(self.src.as_deref().unwrap_or(""));
        let refusal = match &self.kind {
            Kind::Refusal(u) => Some(u.variant()),
            Kind::Verdict(_) => None,
        };
        let (file, shown) = (self.at.as_ref().map(|a| a.file.as_str()), self.to_string());
        let own = [
            ("schema", Some("cpl-diag/1")),
            ("stage", Some(self.stage.name())),
            ("file", file),
            ("module", self.module.as_deref()),
            ("text", Some(shown.as_str())),
            ("refusal", refusal.as_deref()),
            ("origin", self.origin.as_deref()),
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
            notes: m.notes.clone(),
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
            origin: Some(format!("{}:{}", m.origin.0.file(), m.origin.0.line())),
        }
    }
}

/// Whether two spans share a byte; an empty span is the byte it is at.
fn overlaps(a: cpl_diag::Span, b: cpl_diag::Span) -> bool {
    a.start < b.end.max(b.start + 1) && b.start < a.end.max(a.start + 1)
}

/// A fn's unit: from its signature, whose place `at` is, to the end of its body.
fn fn_extent(db: &Db, at: &SourceId) -> SourceId {
    use cpl_syntax::ast::{self, AstNode};
    let item = answered::answered(db, db.get::<crate::front::items::ItemOf>(&at.item));
    let end = item.and_then(|i| {
        (cpl_syntax::SyntaxNode::new_root(i.green).descendants())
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

/// A stage of the IR that `cpl-dev dump-ir --stage` prints: lowering's generic fns, the linked
/// instances once ownership settled their copies, then canonical and optimized.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IrStage {
    Raw,
    Owned,
    Canonical,
    Optimized,
}

impl IrStage {
    /// Each stage, by the name `--stage` takes.
    const NAMES: [(&str, IrStage); 4] = [
        ("raw", IrStage::Raw),
        ("owned", IrStage::Owned),
        ("canonical", IrStage::Canonical),
        ("optimized", IrStage::Optimized),
    ];

    pub fn named(name: &str) -> Option<IrStage> {
        (Self::NAMES.iter())
            .find(|(n, _)| *n == name)
            .map(|(_, s)| *s)
    }
}

/// Each of `fs` as its `Debug` shows it, one after another.
/// `p`'s tables, each sorted by its keys in `items`' order: the part of `emitted` that is
/// hash maps, fixed once where the declarations are at hand.
fn tables(p: &inst::Program, items: &dyn cpl_items::views::Items) -> String {
    use cpl_ir::order::Ordered;
    use std::fmt::Debug;
    fn by_key<K: Ordered + Debug, V: Debug>(
        m: &std::collections::BTreeMap<K, V>,
        items: &dyn cpl_items::views::Items,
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

#[derive(Clone)]
pub(crate) struct Compiled {
    prog: Arc<inst::Program>,
    /// The program's tables, each in the declarations' order (`emitted`).
    tables: String,
    /// The line of the user's file each of the program's origins is on (`Program::origins`).
    lines: Vec<u32>,
    /// The span of the user's file each origin covers, beside `lines`.
    spans: Vec<Option<cpl_diag::Span>>,
    /// The file and line of each origin in a library: a trap there notes it (R09.4.5).
    libs: Vec<Option<(String, u32)>>,
    canon: Arc<Vec<ir::Func<inst::CTy>>>,
    /// What the fast engine and the C++ run: canonical IR less the checks the facts prove.
    opt: Arc<Vec<ir::Func<inst::CTy>>>,
    proved: Vec<cpl_ir::ir::Proved>,
    /// What a run may use, from the snapshot's judge.
    limits: Limits,
    /// The optimizer's transforms (`cpl_opt::transform`), and under a limit the last run.
    transforms: usize,
    last_transform: Option<String>,
    reach: Vec<ir::FuncKey>,
}

/// Every layer through lowering, each run whatever an earlier one found (contracts 1-3).
pub(crate) struct Front {
    loaded: std::sync::Arc<modules::Loaded>,
    found: Found,
    diags: Vec<Diag>,
}

/// What the front end finds of a program, no message placed in its file.
pub(crate) struct Found {
    pub(crate) d: Arc<decls::Decls>,
    pub(crate) top: Arc<lower::Lowered>,
    pub(crate) written: Vec<ir::Func<ty::Ty>>,
    /// Each layer's messages, in the batches they were said in.
    pub(crate) said: Vec<(Stage, Vec<diag::Msg>)>,
    /// The program linked and lowered by ownership, where it checked clean and the caller
    /// asked for it.
    pub(crate) linked: Option<inst::Program>,
    /// What link reached beyond the program's lowering, in the order it asked.
    pub(crate) reach: Vec<ir::FuncKey>,
}

/// A `Lent` copy's fn and the lent shapes its read params take, kept by their hash.
type LentAsk = (ty::FnId, Vec<Option<ty::Ty>>);

/// What [`Reached`] reads of the declarations: signatures, names and fn facts.
pub(crate) trait Views:
    cpl_items::views::Signatures + cpl_items::views::Names + cpl_items::views::FnFacts
{
}
impl<T> Views for T where
    T: cpl_items::views::Signatures + cpl_items::views::Names + cpl_items::views::FnFacts
{
}

/// A fn and the type arguments an instance of it is asked at.
use std::sync::Arc;

/// The bodies link reaches beyond the top level's lowering, each from its keyed answers: a
/// fn's body, a context copy, a library const and a fields-walking fn's instance (R08.2.13),
/// each lowered alone and marked lent where it lends. What each says is its answer's, read by
/// the key link reached it under ([`Reached::said`]).
pub(crate) struct Reached<'a> {
    keyed: &'a linked::DbKeyed<'a>,
    build: Build,
    /// The judge what is said of the bodies is measured against (E0904).
    judge: Option<Judge>,
    items: &'a dyn cpl_items::views::Signatures,
    names: &'a dyn cpl_items::views::Names,
    facts: &'a dyn cpl_items::views::FnFacts,
    lends: linked::DbLends<'a>,
    /// What every body puts in each global's fn-value sets (link's `Inputs::globals`).
    puts: std::collections::BTreeMap<(usize, usize), ty::SetTy>,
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
        Ok(Self::of(keyed, build, d, &top, &low, keyed.global_puts()))
    }
    /// The bodies a constant's run reaches.
    pub(crate) fn run<D: Views + 'a>(
        keyed: &'a linked::DbKeyed<'a>,
        build: &Build,
        d: &'a D,
        run: &consts::RunKey,
    ) -> Result<Self, DbError> {
        let (top, low) = keyed.run_of(run)?;
        let puts = linked::DbKeyed::run_puts(&top.adds);
        Ok(Self::of(keyed, build, d, &top, &low, puts))
    }
    fn of<D: Views + 'a>(
        keyed: &'a linked::DbKeyed<'a>,
        build: &Build,
        d: &'a D,
        top: &check::BodyAnswer,
        low: &lower::Lowered,
        puts: std::collections::BTreeMap<(usize, usize), ty::SetTy>,
    ) -> Self {
        let lends = keyed.lends();
        let mutable: Vec<bool> = low.globals.iter().map(|g| g.row.mutable).collect();
        let marked: Vec<ty::Ty> = low.globals.iter().map(|g| g.ty.clone()).collect();
        let domains = (top.domains.iter())
            .map(|(i, x)| (i.clone(), lower::lowered_dom(d, i, x)))
            .collect();
        let r = Reached {
            keyed,
            build: build.checking(),
            judge: build.judge.clone(),
            items: d,
            names: d,
            facts: d,
            lends,
            puts,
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
    /// The run linked from its top level's fns, the fns `fns` and every global, with events or
    /// not, `trace` the fns filling `@role(trace)`, and verified: the program and what link
    /// reached. Every build reaches its program this way; `staged::own_lowered` comes next.
    pub(crate) fn build(
        &self,
        trace: &[ty::FnId],
        values: &dyn check::Consts,
        fns: &[ir::FuncKey],
        set: RootSet,
        events: bool,
    ) -> (inst::Program, Vec<ir::FuncKey>) {
        use cpl_ir::verify::{all, callees, Stage};
        let (mut prog, reach) = self.link(trace, values, fns, set, events);
        // A program link rejected can be partial (it stops at an instantiation that does not
        // end), so there is nothing sound to verify or lower; link's error is the answer.
        if prog.errors.is_empty() {
            let fast = callees(&prog.insts);
            let n = prog.globals.len();
            prog.errors
                .extend(all(&prog.insts, Stage::Instances, &fast, n));
        }
        (prog, reach)
    }
    fn link(
        &self,
        trace: &[ty::FnId],
        values: &dyn check::Consts,
        fns: &[ir::FuncKey],
        set: RootSet,
        events: bool,
    ) -> (inst::Program, Vec<ir::FuncKey>) {
        let rows = Default::default();
        let v = inst::Inputs {
            decls: &inputs::LinkView::new(self.items, self.names, &rows, Some(values)),
            globals: &self.puts,
            trace,
            fns: &inputs::Given::of(&self.top.funcs),
            bodies: self,
            structs: &|s| lower::fields(self.items, values, s),
            checks: self.build.checks,
        };
        let (mut p, reach) = inst::link(v, &found::roots(fns, self.top.globals.len(), set), events);
        let growth = std::mem::take(&mut p.growth);
        p.errors
            .extend(growth.iter().map(|g| said::growth_msg(self.items, g)));
        (p, reach)
    }
    /// One body group lowered, marked against what each fn it calls lends and the globals
    /// as the top level marked them.
    fn marked_in(&self, fs: &[ir::Func<ty::Ty>]) -> Vec<ir::Func<ty::Ty>> {
        let mut globals = self.marked.clone();
        let group = fs.iter().cloned();
        let d = inputs::OwnView(self.items);
        own::mark_group(&d, group, &mut globals, &self.mutable, &self.lends).0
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
    /// Keeps each context copy `copies` asks for, by the copy it names: its key names it by
    /// hash, which any query reads back.
    fn ask(&self, copies: &[check::CopyAsk]) {
        for c in copies {
            self.keyed.db().intern(c.copy().1, c.clone());
        }
    }
    /// The context copies body `k`'s answer asks for, kept for their keys to name.
    fn asks_of(&self, k: &ir::FuncKey) -> Vec<(ty::FnId, u64)> {
        let (keyed, build) = (self.keyed, &self.build);
        let answer = match k {
            ir::FuncKey::Decl(g) | ir::FuncKey::Lent(g, _) => keyed.body_answer(build, *g),
            ir::FuncKey::Ctx(g, c) => {
                (self.copy_ask(*g, *c)).and_then(|ask| keyed.copy_answer(build, &ask))
            }
            ir::FuncKey::Main | ir::FuncKey::Case | ir::FuncKey::Lambda(_) => None,
            ir::FuncKey::Const(_) => None,
        };
        let Some(a) = answer else {
            return Vec::new();
        };
        self.ask(&a.copies);
        a.copies.iter().map(|c| c.copy()).collect()
    }
    fn copy_ask(&self, g: ty::FnId, c: u64) -> Option<check::CopyAsk> {
        let ask = self.keyed.db().interned::<check::CopyAsk>(c);
        ask.filter(|a| a.copy() == (g, c))
    }
    /// What reaching `r` says: its answer's errors and what is said of its fn beyond them, then
    /// lowering's errors.
    pub(crate) fn said(&self, r: &ir::FuncKey) -> (Vec<diag::Msg>, Vec<diag::Msg>) {
        let (keyed, build) = (self.keyed, &self.build);
        let errors = |l: Option<Arc<lower::Lowered>>| l.map_or_else(Vec::new, |l| l.errors.clone());
        let of_fn = |g: ty::FnId, msgs: &[diag::Msg], tf: &check::TypedFn| {
            let mut out = msgs.to_vec();
            out.extend(said::fn_said(keyed, self.facts, g));
            out.extend(said::decided(keyed, g, tf));
            out
        };
        match r {
            ir::FuncKey::Decl(g) => match keyed.body_answer(build, *g) {
                Some(a) => (
                    of_fn(*g, &a.said(self.judge.as_ref()), &a.typed),
                    errors(keyed.lowered_answer(build, *g)),
                ),
                None => Default::default(),
            },
            ir::FuncKey::Ctx(g, c) => {
                let Some(ask) = self.copy_ask(*g, *c) else {
                    return Default::default();
                };
                match keyed.copy_answer(build, &ask) {
                    Some(a) => (
                        of_fn(*g, &a.said(self.judge.as_ref()), &a.typed),
                        errors(keyed.lowered_copy(build, &ask)),
                    ),
                    None => Default::default(),
                }
            }
            ir::FuncKey::Const(c) => match keyed.const_answer(*c) {
                Some(_) => (Vec::new(), errors(keyed.lowered_const(*c))),
                None => Default::default(),
            },
            ir::FuncKey::Main
            | ir::FuncKey::Case
            | ir::FuncKey::Lent(..)
            | ir::FuncKey::Lambda(_) => Default::default(),
        }
    }
}

impl inst::Reachable for Reached<'_> {
    fn log(&self) -> cpl_base::log::Log<'_> {
        check::Keyed::log(self.keyed)
    }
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
            ir::FuncKey::Lent(g, c) => {
                let (_, shapes) = self.keyed.db().interned::<LentAsk>(*c)?;
                let a = keyed.body_answer(build, *g)?;
                self.ask(&a.copies);
                let mut l = (*keyed.lowered_answer(build, *g)?).clone();
                l.funcs = vec![own::lent_copy(&l.funcs, k, &shapes)?];
                Some(self.reached(Some(&l), &a.domains, &a.adds))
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
    fn lent_copy(
        &self,
        g: ty::FnId,
        shapes: &[Option<ty::Ty>],
    ) -> Option<(u64, Arc<inst::Reached>)> {
        let ask: LentAsk = (g, shapes.to_vec());
        let mut h = cpl_base::ids::StableHasher::new(0);
        std::hash::Hash::hash(&ask, &mut h);
        let c = std::hash::Hasher::finish(&h);
        self.keyed.db().intern(c, ask);
        let r = inst::Reachable::body(self, &ir::FuncKey::Lent(g, c))?;
        Some((c, r))
    }
    fn masked(&self, k: &ir::FuncKey) -> ir::FuncKey {
        self.mask(k)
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
    reach: &'r [&'r ir::FuncKey],
) -> impl Iterator<Item = (ir::FuncKey, ir::Func<ty::Ty>)> + 'r {
    use inst::Reachable;
    (reach.iter().flat_map(move |k| reached.body(k)))
        .flat_map(|r| r.funcs.clone())
        .map(|f| (f.key.clone(), f))
}

/// What of the program a whole check seeds: the library modules whose every fn it checks, and
/// the top-level items it checks in order. A keyed answer's check seeds nothing and checks only
/// what its answer asks for (structure.md change 1b).
pub(crate) struct Seed<'s> {
    pub top: &'s [ItemId],
}

/// A check over `d`: the declared domains, and with `seed` the program's items and bodies.
pub(crate) fn checker<'a>(cx: CheckCx<'a>, build: Build, seed: Option<Seed>) -> check::Checker<'a> {
    let d = cx.d;
    let mut c = check::Checker::new(&cx, build);
    for k in &d.dom_keys {
        c.declared_dom(k.clone());
    }
    for (i, name) in &d.fresh_doms {
        c.fresh_dom(i.clone(), name);
    }
    let Some(Seed { top }) = seed else {
        return c;
    };
    db_items::seeded(c, &d.seed(cx.consts), top)
}

/// Whether fn `id`'s body is answered as soon as its module is checked. A made fn (a record's
/// impls, a derived one) and one of an impl that is not live are answered once link reaches them.
fn answered_alone(d: &dyn cpl_items::views::Items, id: ty::FnId) -> bool {
    let f = d.f(id);
    let later = |i: decls::ImplId| {
        let made = matches!(d.imp(i).for_, ty::Ty::Struct(s, ..) if d.s(s).record);
        !d.live(i) || made
    };
    !matches!(f.body, decls::Body::Synth(_))
        && !matches!(f.owner, Some(decls::Owner::Impl(i)) if later(i))
}

/// A whole build's link roots: every fn of `fns` and the first `globals` globals.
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

/// A linked program, its ownership decided, as canonical IR: the one way a program's and a
/// constant's builds reach the engine and the C++. Link's messages stop it, then, with
/// `events`, the semantic events are added, and what canonicalizing says stops it too.
pub(crate) fn canonical(
    names: &dyn cpl_items::views::Names,
    items: &dyn cpl_items::views::Items,
    prog: &mut inst::Program,
    events: bool,
) -> Result<Vec<ir::Func<cpl_ir::prog::CTy>>, Vec<diag::Msg>> {
    if events && prog.errors.is_empty() {
        // Adding events chooses no impl, so it needs no constant's value.
        inst::add_events(
            prog,
            &inputs::LinkView::new(items, names, &Default::default(), None),
        );
    }
    if !prog.errors.is_empty() {
        return Err(prog.errors.clone());
    }
    let canon = inst::canonicalize(prog, &cpl_own::expand_calls)?;
    if !prog.errors.is_empty() {
        return Err(prog.errors.clone());
    }
    Ok(canon)
}

/// What `compile` checks and lowers, unit by unit, and every diagnostic: the editor's view of a
/// program that need not compile.
pub(crate) fn units(
    db: &Db,
    root: &FileId,
    judge: Option<&Judge>,
    checks: Checks,
) -> (Vec<Unit>, Vec<Diag>) {
    let f = match front(
        db,
        root,
        &Build::program(judge.cloned(), checks),
        Some(false),
    ) {
        Ok(f) => f,
        Err(e) => return (Vec::new(), vec![Diag::internal(&e)]),
    };
    let fns = f.found.d.fns.ids().filter(|id| {
        let fd = f.found.d.f(*id);
        // A derived impl's methods are made, not written: they are the struct's.
        let derived = matches!(fd.owner, Some(decls::Owner::Impl(i)) if f.found.d.impls[i].derived);
        f.found.d.of_program(fd.module) && !derived && fd.intrinsic.is_none() && !fd.bodiless()
    });
    let fns = fns.map(|id| {
        let fd = f.found.d.f(id);
        let k = ir::FuncKey::Decl(id);
        let lowered = f.found.top.funcs.iter().any(|w| w.key == k)
            || f.found.written.iter().any(|w| w.key == k);
        (Some(fd.name.clone()), fn_extent(db, &fd.span), lowered)
    });
    let bodies = check_cx::DbBodies::new(db, &linked::Scope::Program(root.clone()));
    let statements = (f.found.d.statements.iter())
        .filter_map(|id| Some((id.clone(), cpl_items::views::Bodies::item(&bodies, id)?)))
        .map(|(off, s)| {
            let span = off.at(cpl_syntax::ast::AstNode::syntax(&s).span());
            (
                None,
                span,
                f.found.top.funcs.iter().any(|w| w.key == ir::FuncKey::Main),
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
                untyped: (f.found.top.funcs.iter().chain(&f.found.written))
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
    /// The instances holding an error type (`cpl_ir::verify::error_typed`).
    pub fn error_typed(&self) -> Vec<String> {
        let callees = cpl_ir::verify::callees(&self.prog.insts);
        cpl_ir::verify::error_typed(&self.prog.insts, &callees, self.prog.globals.len())
    }

    /// Runs on the engine, the one evaluator, on the calling thread.
    pub fn run(&self, input: &str) -> Outcome {
        self.run_on(self.input(input))
    }

    /// The engine, which starts runs of the program as sessions (contract 7).
    pub fn engine(&self) -> cpl_engine::Engine<'_> {
        cpl_engine::Engine::new(&self.prog, &self.opt)
    }

    /// Runs `input` on the engine, on the calling thread.
    pub fn run_on(&self, input: RunInput) -> Outcome {
        let log = input.log.clone();
        self.trapped(log, cpl_engine::run(&self.prog, &self.opt, input))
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
            log: None,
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

    pub fn cpp(&self) -> String {
        self.cpp_in(cpp::Style::Compact)
    }

    /// `cpp()` laid out to read: one statement a line, the printer's own names.
    pub fn cpp_readable(&self) -> String {
        self.cpp_in(cpp::Style::Readable)
    }

    fn cpp_in(&self, style: cpp::Style) -> String {
        cpp::emit(&self.prog, &self.opt, &self.lines, &self.limits, style)
    }

    /// `cpp()` cut into its named parts (`cpl_cpp::parts`).
    pub fn cpp_parts(&self) -> Vec<(String, String)> {
        let style = cpp::Style::Compact;
        cpp::parts(&self.prog, &self.opt, &self.lines, &self.limits, style)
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
        for f in (Arc::make_mut(&mut self.prog).insts.iter_mut())
            .chain(Arc::make_mut(&mut self.canon))
            .chain(Arc::make_mut(&mut self.opt))
        {
            f.fast = None;
        }
    }

    /// The checks optimized IR leaves out, each with the facts' reason being its site.
    pub fn proved(&self) -> &[cpl_ir::ir::Proved] {
        &self.proved
    }
}

#[cfg(test)]
mod tests;
