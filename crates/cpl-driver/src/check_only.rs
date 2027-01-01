//! A program checked and no further, the isolated check harness's answer (check.md 8, K0): its
//! syntax, declaration and check diagnostics, each of its fn bodies as the checker answered it
//! alone, and each top-level item as the top level answered it, every span in the program's
//! file. Nothing is lowered, linked or ownership-checked, so a case's time is the front half's
//! alone.
mod lint;

use crate::check::{Resolution, TExpr, TStmt, TypeRef, TypedFn, TK};
use crate::host::in_program;
use crate::{Diag, Stage};
use cpl_base::build::Build;
use cpl_base::ids::{FileId, ItemId, SourceId, PROGRAM};
use cpl_db::db::{Db, DbError};
use cpl_diag::{Diagnostic, Span};
use cpl_items::decls::{self, Decls};
use cpl_items::views::Signatures;
use cpl_syntax::{NodeKind, SyntaxNode};
use cpl_ty::ty::{self, Ty, VarRef};
use std::collections::BTreeMap;
use std::fmt::Write;

/// What the checker answers of a program, through checking alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckOnly {
    pub diagnostics: Vec<(Stage, Diagnostic)>,
    /// The program's own fn bodies, in declaration order, then its top-level items that hold
    /// code, in the order the top level runs them.
    pub bodies: Vec<CheckedBody>,
}

/// One fn body as the checker answered it alone, or one top-level item as the top level did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedBody {
    /// What it is: `fn add`, `fn Grid.at` for a method, `top level` for a top-level item.
    pub name: String,
    /// The item's text: a fn's header and body, or the top-level statement.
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
    let judge = build.judge.clone();
    let build = &build.checking();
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
    said.extend(staged(Stage::Check, &top.said(judge.as_ref())));
    let answers = program_bodies(&keyed, build, &*d, d.fns.ids());
    let domains: BTreeMap<ty::DomId, String> = (top.domains.iter())
        .chain(answers.iter().flat_map(|(_, a)| &a.domains))
        .map(|(i, info)| (i.clone(), info.shown()))
        .collect();
    let mut bodies = Vec::new();
    for (f, a) in &answers {
        let f = *f;
        said.extend(staged(Stage::Check, &a.said(judge.as_ref())));
        let names = Names {
            d: &d,
            written: crate::show::AsWritten {
                loaded: &loaded,
                items: &*d,
                domains: &domains,
            },
            top: &top.typed,
            f: Some(f),
            body: &a.typed,
        };
        let item = &d.f(f).item;
        let name = format!("fn {}", crate::index::fn_path(&d, f).name);
        let owners = owners(&a.typed.body, Some(item));
        bodies.extend(names.item(db, item, name, &owners)?);
    }
    let names = Names {
        d: &d,
        written: crate::show::AsWritten {
            loaded: &loaded,
            items: &*d,
            domains: &domains,
        },
        top: &top.typed,
        f: None,
        body: &top.typed,
    };
    let owners = owners(&top.typed.body, None);
    let mut items: Vec<&ItemId> = Vec::new();
    top.typed.body.each(&mut |e| {
        let item = owners.get(&(e as *const TExpr));
        if let Some(i) = item.filter(|i| &*i.module == PROGRAM && !items.contains(i)) {
            items.push(i);
        }
    });
    for item in items {
        bodies.extend(names.item(db, item, "top level".to_string(), &owners)?);
    }
    said.sort_by_key(Diag::order);
    Ok(CheckOnly {
        diagnostics: in_program(&said),
        bodies,
    })
}

fn program_bodies(
    keyed: &crate::linked::DbKeyed<'_>,
    build: &Build,
    d: &(impl cpl_items::views::Items + cpl_items::views::Names),
    ids: impl Iterator<Item = ty::FnId>,
) -> Vec<(ty::FnId, std::sync::Arc<crate::check::BodyAnswer>)> {
    let alone: Vec<ty::FnId> = ids
        .filter(|&id| d.of_program(d.f(id).module) && crate::answered_alone(d, id))
        .collect();
    keyed.check_bodies(build, &alone);
    (alone.iter())
        .filter_map(|&f| Some((f, keyed.body_answer(build, f)?)))
        .collect()
}

/// A dropped value must be a written expression statement. Lowered expressions
/// can contain extra statements for argument evaluation and control flow.
pub(crate) fn unused_values(db: &Db, root: &FileId, build: &Build) -> Result<Vec<Span>, DbError> {
    use cpl_syntax::ast::{self, AstNode};
    let hits = expression_spans(db, root, build, |d, body, hits| {
        body.each(&mut |expr| {
            if let TK::Block(stmts, _) = &expr.kind {
                for stmt in stmts {
                    if let TStmt::Expr(value) = stmt {
                        if value.ty != Ty::Unit
                            && !matches!(&value.kind, TK::Call { f, .. } if d.f(f.decl).droppable)
                        {
                            hits.push((value, ()));
                        }
                    }
                }
            }
        })
    })?;
    let mut hits: Vec<_> = hits.into_iter().map(|(span, ())| span).collect();
    if !hits.is_empty() {
        hits.sort_by_key(|span| (span.start, span.end));
        hits.dedup();
        let written: std::collections::BTreeSet<_> = crate::host::tree(db, root)
            .into_iter()
            .flat_map(|tree| tree.descendants())
            .filter_map(|node| {
                if let Some(stmt) = ast::ExprStmt::cast(node.clone()) {
                    return stmt.expr();
                }
                let stmt = ast::LetStmt::cast(node)?;
                let mut patterns = stmt.patterns();
                let (Some(ast::Pattern::Wildcard(_)), None) = (patterns.next(), patterns.next())
                else {
                    return None;
                };
                stmt.value()
            })
            .map(|e| e.syntax().span())
            .collect();
        hits.retain(|span| written.contains(span));
    }
    Ok(hits)
}

pub(crate) fn typed_lints(
    db: &Db,
    root: &FileId,
    build: &Build,
) -> Result<Vec<(Span, &'static cpl_diag::lint::Rule)>, DbError> {
    expression_spans(db, root, build, |d, body, hits| {
        lint::lint_expr(d, body, &mut BTreeMap::new(), hits);
    })
}

/// Map checked expressions to source only for bodies with a match.
fn expression_spans<T>(
    db: &Db,
    root: &FileId,
    build: &Build,
    visit: impl for<'a> Fn(&dyn Signatures, &'a TExpr, &mut Vec<(&'a TExpr, T)>),
) -> Result<Vec<(Span, T)>, DbError> {
    let build = &build.checking();
    let d = db.get::<crate::linked::Declared>(root)?.0;
    let top = db
        .get::<crate::linked::Top>(&(root.clone(), build.clone()))?
        .0;
    let keyed = crate::linked::DbKeyed::program(db, root, build);
    let mut hits = Vec::new();
    let mut collect = |body: &TExpr, item: Option<&ItemId>| -> Result<(), DbError> {
        let mut matches = Vec::new();
        visit(&*d, body, &mut matches);
        if matches.is_empty() {
            return Ok(());
        }
        let owners = owners(body, item);
        for (expr, tag) in matches {
            let Some(item) = owners.get(&(expr as *const TExpr)) else {
                continue;
            };
            if &*item.module == PROGRAM {
                if let Some(start) = db.get::<crate::front::items::ItemAt>(item)? {
                    hits.push((
                        Span::new(start + expr.span.start, start + expr.span.end),
                        tag,
                    ));
                }
            }
        }
        Ok(())
    };
    collect(&top.typed.body, None)?;
    for (f, answer) in program_bodies(&keyed, build, &*d, d.fns.ids()) {
        collect(&answer.typed.body, Some(&d.f(f).item))?;
    }
    Ok(hits)
}

/// The item whose text each node of a body lies in, its span counted from that item's start.
type Owners = BTreeMap<*const TExpr, ItemId>;

/// Which item's text each node of `body` lies in: `item`'s, until a `TStmt::Item` names another
/// for the rest of its block, as a default argument's block and the top level's statements do.
fn owners(body: &TExpr, item: Option<&ItemId>) -> Owners {
    let mut out = Owners::new();
    own(&mut |f| body.each(f), item.cloned(), &mut out);
    out
}

/// A walk over some nodes, handing each to its visitor.
type Walk<'a, 'w> = dyn FnMut(&mut dyn FnMut(&'a TExpr)) + 'w;

/// Gives `item` to each node `walk` visits, then settles each block among them that names an
/// item, outer blocks before inner ones, so each inner block starts from its settled owner.
fn own<'a>(walk: &mut Walk<'a, '_>, item: Option<ItemId>, out: &mut Owners) {
    let names = |s: &TStmt| matches!(s, TStmt::Item(_) | TStmt::Cases(..));
    let mut blocks = Vec::new();
    walk(&mut |e| {
        if let Some(i) = &item {
            out.insert(e, i.clone());
        }
        if matches!(&e.kind, TK::Block(ss, _) if ss.iter().any(names)) {
            blocks.push(e);
        }
    });
    for b in blocks {
        let TK::Block(ss, tail) = &b.kind else {
            continue;
        };
        let start = out.get(&(b as *const TExpr)).cloned();
        let end = own_stmts(ss, start, out);
        if let Some(t) = tail {
            own(&mut |f| t.each(f), end.clone(), out);
        }
    }
}

/// [`own`] over a block's statements from `item`, each `TStmt::Item` naming the owner of those
/// after it; the owner at the block's end.
fn own_stmts(ss: &[TStmt], mut item: Option<ItemId>, out: &mut Owners) -> Option<ItemId> {
    for s in ss {
        match s {
            TStmt::Item(i) => item = Some(i.clone()),
            TStmt::Cases(count, inner) => {
                if let Some(c) = count {
                    own(&mut |f| c.each(f), item.clone(), out);
                }
                own_stmts(inner, item.clone(), out);
            }
            s => own(&mut |f| s.each(f), item.clone(), out),
        }
    }
    item
}

/// What a body's nodes and names show, from the declarations and the top level it reads: a fn's
/// body, or the top level's.
struct Names<'a> {
    d: &'a Decls,
    /// How a type names a domain or a constant: as written, the way hover does.
    written: crate::show::AsWritten<'a>,
    top: &'a TypedFn,
    /// The fn whose body it is; `None` for the top level's.
    f: Option<ty::FnId>,
    body: &'a TypedFn,
}

impl Names<'_> {
    /// What the body checked of `item`'s text, called `name`: the nodes and the names that lie
    /// there, and the parser's missing expressions in it. `None` when the item has no text.
    fn item(
        &self,
        db: &Db,
        item: &ItemId,
        name: String,
        owners: &Owners,
    ) -> Result<Option<CheckedBody>, DbError> {
        use crate::front::items::{ItemAt, ItemOf, ItemSpans};
        let (Some(start), Some(text), Some(spans)) = (
            db.get::<ItemAt>(item)?,
            db.get::<ItemOf>(item)?,
            db.get::<ItemSpans>(item)?,
        ) else {
            return Ok(None);
        };
        let at = |s: Span| Span::new(start + s.start, start + s.end);
        let paths = crate::show::ItemPaths(self.d);
        let mut types = Vec::new();
        self.body.body.each(&mut |e| {
            if owners.get(&(e as *const TExpr)) == Some(item) {
                types.push((at(e.span), self.ty(&e.ty, &paths)));
            }
        });
        let resolved = (self.body.resolved.iter())
            .filter(|r| r.at.item == *item)
            .filter_map(|r| {
                let at = *spans.get(r.at.node.0 as usize)?;
                Some((at, self.resolution(&r.to, &paths)))
            })
            .collect();
        let missing = (SyntaxNode::new_root(text.green.clone()).descendants())
            .filter(|n| n.kind() == NodeKind::MissingExpr)
            .map(|n| at(n.span()))
            .collect();
        Ok(Some(CheckedBody {
            name,
            span: Span::new(start, start + text.green.width()),
            types,
            resolved,
            missing,
        }))
    }

    fn ty(&self, t: &Ty, paths: &crate::show::ItemPaths) -> String {
        cpl_ty::show::ty_text_with(t, paths, &self.written)
    }

    fn resolution(&self, to: &Resolution, paths: &crate::show::ItemPaths) -> String {
        use Resolution as R;
        let d = self.d;
        let fn_name = |f: ty::FnId| crate::index::fn_path(d, f).name.to_string();
        let generic = |p: usize| {
            let g = self.f.and_then(|f| d.f(f).generics.get(p));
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
            R::PerField(each) => {
                let each: Vec<String> = each.iter().map(|t| self.resolution(t, paths)).collect();
                format!("per field: {}", each.join(" | "))
            }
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
        for b in &self.bodies {
            let _ = writeln!(out, "{} at {}", b.name, at(b.span.start));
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
