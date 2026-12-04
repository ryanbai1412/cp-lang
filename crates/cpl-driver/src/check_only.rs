//! A program checked and no further, the isolated check harness's answer (check.md 8, K0): its
//! syntax, declaration and check diagnostics, and each of its fn bodies as the checker answered
//! it alone, every span in the program's file. Nothing is lowered, linked or ownership-checked,
//! so a case's time is the front half's alone. The top level gives diagnostics only: its nodes'
//! spans are relative to items they do not name until K1's `spans(item)`.
use crate::check::{Resolution, TExpr, TStmt, TypeRef, TypedFn, TK};
use crate::host::in_program;
use crate::{Diag, Stage};
use cpl_base::build::Build;
use cpl_base::ids::{FileId, SourceId};
use cpl_db::db::{Db, DbError};
use cpl_diag::{Diagnostic, Span};
use cpl_items::decls::{self, Decls};
use cpl_syntax::{NodeKind, SyntaxNode};
use cpl_ty::ty::{self, Ty, VarRef};
use std::collections::BTreeSet;
use std::fmt::Write;

/// What the checker answers of a program, through checking alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckOnly {
    pub diagnostics: Vec<(Stage, Diagnostic)>,
    /// The internal errors the checker said that every run drops once it says anything else
    /// (`Msg::unexplained`, the driver's filter K3c deletes): `recover.no-internal` counts them.
    pub hidden: Vec<(Stage, Diagnostic)>,
    /// The program's own fn bodies, in declaration order.
    pub bodies: Vec<CheckedBody>,
}

/// One fn body as the checker answered it alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedBody {
    /// The fn's path: `add`, or `Grid.at` for a method.
    pub name: String,
    /// The fn's item's text: its header and body.
    pub span: Span,
    /// Each expression node, a node before those inside it, and its type as diagnostics show
    /// it. Desugared nodes may share a span; the first of them is the one the user wrote.
    pub types: Vec<(Span, String)>,
    /// Each name token the body resolved, in source order, and what it names: `fn add`,
    /// `local total`, `field Point.x`.
    pub resolved: Vec<(Span, String)>,
    /// Each place the parser found no expression where one was wanted (a `MissingExpr` node),
    /// a point: its node's type, if any, is in `types` at the same span.
    pub missing: Vec<Span>,
}

pub(crate) fn check_only(db: &Db, root: &FileId, build: &Build) -> Result<CheckOnly, DbError> {
    let loaded = crate::front::load(db, root);
    let rejected: Vec<SourceId> = (loaded.poisoned.iter().cloned())
        .chain(loaded.errors.iter().filter_map(|m| m.at.clone()))
        .collect();
    let staged =
        |stage, es: &[crate::diag::Msg]| crate::said::staged(stage, es, &loaded, &rejected);
    let mut said = staged(Stage::Syntax, &loaded.errors);
    let d = db.get::<crate::linked::Declared>(root)?.0;
    said.extend(staged(Stage::Decls, &d.errors));
    let keyed = crate::linked::DbKeyed::program(db, root, build);
    let top = db
        .get::<crate::linked::Top>(&(root.clone(), build.clone()))?
        .0;
    said.extend(staged(Stage::Check, &top.msgs));
    let decided = crate::check::top_decided(&keyed, &top.typed.calls);
    said.extend(staged(Stage::Check, &decided));
    let alone: Vec<ty::FnId> = (d.fns.ids())
        .filter(|&id| d.of_program(d.f(id).module) && crate::answered_alone(&*d, id))
        .collect();
    keyed.check_bodies(build, &alone);
    let mut bodies = Vec::new();
    for f in alone {
        let Some(a) = keyed.body_answer(build, f) else {
            continue;
        };
        said.extend(staged(Stage::Check, &a.msgs));
        let item = &d.f(f).item;
        let start = db.get::<crate::front::items::ItemAt>(item)?;
        let text = db.get::<crate::front::items::ItemOf>(item)?;
        if let (Some(start), Some(text)) = (start, text) {
            let names = Names {
                d: &d,
                top: &top.typed,
                f,
                body: &a.typed,
            };
            let missing = (SyntaxNode::new_root(text.green.clone()).descendants())
                .filter(|n| n.kind() == NodeKind::MissingExpr)
                .map(|n| Span::new(start + n.span().start, start + n.span().end))
                .collect();
            bodies.push(names.body(Span::new(start, start + text.green.width()), missing));
        }
    }
    let mut hidden = Vec::new();
    if said.iter().any(|d| !d.unexplained) {
        (hidden, said) = said.into_iter().partition(|d| d.unexplained);
    }
    said.sort_by_key(Diag::order);
    Ok(CheckOnly {
        diagnostics: in_program(&said),
        hidden: in_program(&hidden),
        bodies,
    })
}

/// What a body's nodes and names show, from the declarations and the top level it reads.
struct Names<'a> {
    d: &'a Decls,
    top: &'a TypedFn,
    f: ty::FnId,
    body: &'a TypedFn,
}

impl Names<'_> {
    /// The body of the fn whose item's text is `span`, the parser's missing expressions in it at
    /// `missing`.
    fn body(&self, span: Span, missing: Vec<Span>) -> CheckedBody {
        let at = |s: Span| Span::new(span.start + s.start, span.start + s.end);
        let paths = crate::show::ItemPaths(self.d);
        let item = &self.d.f(self.f).item;
        // A default argument is a block naming the item that declares it, its spans read in that
        // item's text (`default_arg`): its nodes are not this body's.
        let mut elsewhere: BTreeSet<*const TExpr> = BTreeSet::new();
        (self.body.body).each(&mut |e| {
            if let TK::Block(stmts, _) = &e.kind {
                if matches!(stmts.first(), Some(TStmt::Item(i)) if i != item) {
                    e.each(&mut |inner| {
                        elsewhere.insert(inner);
                    });
                    elsewhere.remove(&(e as *const TExpr));
                }
            }
        });
        let mut types = Vec::new();
        (self.body.body).each(&mut |e| {
            if !elsewhere.contains(&(e as *const TExpr)) {
                types.push((at(e.span), self.ty(&e.ty, &paths)));
            }
        });
        let resolved = (self.body.resolved.iter())
            .filter(|r| r.item == *item)
            .map(|r| (at(r.at), self.resolution(&r.to, &paths)))
            .collect();
        CheckedBody {
            name: crate::index::fn_path(self.d, self.f).name.to_string(),
            span,
            types,
            resolved,
            missing,
        }
    }

    fn ty(&self, t: &Ty, paths: &crate::show::ItemPaths) -> String {
        cpl_ty::show::ty_text(t, paths)
    }

    fn resolution(&self, to: &Resolution, paths: &crate::show::ItemPaths) -> String {
        use Resolution as R;
        let d = self.d;
        let fn_name = |f: ty::FnId| crate::index::fn_path(d, f).name.to_string();
        let generic = |p: usize| {
            let g = d.f(self.f).generics.get(p);
            g.map_or_else(|| format!("#{p}"), |g| d.text(*g).to_string())
        };
        let domain = |i: &ty::DomId| self.ty(&Ty::Dom(i.clone()), paths);
        match to {
            R::Binds(v) | R::Var(v) => self.var(v),
            R::BindsDomain { name, .. } => format!("domain {name}"),
            R::BindsType { name, .. } => format!("type {name}"),
            R::Fn { fn_, .. } => format!("fn {}", fn_name(*fn_)),
            R::Method { fn_, .. } => format!("method {}", fn_name(*fn_)),
            R::Candidates(fns) => match fns.first() {
                Some(f) => format!("candidates {}", fn_name(*f)),
                None => "candidates".to_string(),
            },
            R::Const(c) => format!("const {}", d.consts[*c].name),
            R::Field { struct_, index } => {
                let s = d.s(*struct_);
                let field = s.fields.get(*index).map_or("?", |f| d.text(f.0));
                format!("field {}.{field}", s.name)
            }
            R::Variant { enum_, index } => {
                let e = d.s(*enum_);
                let variant = e.variants.get(*index).map_or("?", |v| d.text(v.0));
                format!("variant {}.{variant}", e.name)
            }
            R::Param { fn_, index } => {
                let param = d.f(*fn_).params.get(*index).map_or("?", |p| &*p.name);
                format!("label {}.{param}", fn_name(*fn_))
            }
            R::Type(TypeRef::Struct(s)) => format!("type {}", d.s(*s).name),
            R::Type(TypeRef::Alias(a)) => format!("type {}", d.aliases[*a].name),
            R::Type(TypeRef::Made(item)) => format!("type {}", item.name),
            R::Type(TypeRef::Body(t)) => format!("type {}", self.ty(t, paths)),
            R::Type(TypeRef::Core(c)) => format!("type {}", crate::index::core_name(*c)),
            R::Type(TypeRef::Generic(p)) => format!("type param {}", generic(*p)),
            R::Type(TypeRef::Domain(i)) | R::Type(TypeRef::Owned { dom: i, .. }) => {
                format!("domain {}", domain(i))
            }
            R::Context(c) => format!("context {}", d.contexts[*c].name),
            R::CtxField { ctx, index } => {
                let c = &d.contexts[*ctx];
                let field = c.fields.get(*index).map_or("?", |f| d.text(f.name));
                format!("context field {}.{field}", c.name)
            }
            R::TypeValue { param } => format!("value param {}", generic(*param)),
            R::Error { .. } => "nothing".to_string(),
        }
    }

    fn var(&self, v: &VarRef) -> String {
        let name = |locals: &[crate::check::Local], l: usize| {
            locals
                .get(l)
                .map_or_else(|| format!("#{l}"), |l| l.name.clone())
        };
        match v {
            VarRef::Local(l) if self.body.params.contains(l) => {
                format!("param {}", name(&self.body.locals, *l))
            }
            VarRef::Local(l) => format!("local {}", name(&self.body.locals, *l)),
            VarRef::Global(g) => format!("global {}", name(&self.top.locals, *g)),
            VarRef::Named(ty::Named::Top(t)) => {
                let g = self.top.locals.iter().position(|l| l.binds == Some(*t));
                format!(
                    "global {}",
                    g.map_or("?".to_string(), |g| name(&self.top.locals, g))
                )
            }
            VarRef::Named(ty::Named::Const(c)) => {
                format!("const {}", self.d.consts[decls::ConstId(*c)].name)
            }
        }
    }
}

impl CheckOnly {
    /// The answer as text over `text`, the program it checked: each diagnostic, then each
    /// body's nodes and names by line and column (`cpl-dev check`).
    pub fn printed(&self, text: &str) -> String {
        let at = |o: u32| {
            let before = &text[..(o as usize).min(text.len())];
            let line = before.matches('\n').count() + 1;
            let col = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
            format!("{line}:{col}")
        };
        let written = |s: Span| {
            let w = text.get(s.start as usize..s.end as usize).unwrap_or("?");
            let w = w.split('\n').next().unwrap_or("");
            match w.len() > 40 {
                true => format!("{}..", &w[..w.floor_char_boundary(40)]),
                false => w.to_string(),
            }
        };
        let mut out = String::new();
        for (stage, d) in &self.diagnostics {
            let _ = writeln!(
                out,
                "{} {} [{stage:?}] {}",
                at(d.span.start),
                d.code.0,
                d.message
            );
        }
        for (stage, d) in &self.hidden {
            let _ = writeln!(
                out,
                "{} {} [{stage:?}] hidden: {}",
                at(d.span.start),
                d.code.0,
                d.message
            );
        }
        for b in &self.bodies {
            let _ = writeln!(out, "fn {} at {}", b.name, at(b.span.start));
            for (s, t) in &b.types {
                let _ = writeln!(out, "  {} `{}`: {t}", at(s.start), written(*s));
            }
            for (s, r) in &b.resolved {
                let _ = writeln!(out, "  {} `{}` resolves {r}", at(s.start), written(*s));
            }
        }
        out
    }
}
