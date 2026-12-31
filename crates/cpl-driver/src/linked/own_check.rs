//! `own_check`: the ownership errors of a scope's bodies. A program's are checked a group at a
//! time (`own_group`), each group with the groups it reaches, so an edit inside one fn's body
//! checks again only the groups that reach it (core-plan W6).
use super::*;
use crate::answered_alone;
use cpl_ir::ir::{FuncKey, Target, EK};
use cpl_ty::ty::{CloRef, FnId, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// `own_check(scope, build, tops)`: the ownership errors of each body of `scope`, by fn (`None`:
/// the top level), each body checked once before link (R7).
pub struct OwnCheck;
#[derive(Clone, PartialEq, Eq)]
pub struct OwnErrors {
    pub errors: std::collections::BTreeMap<Option<cpl_ty::ty::FnId>, Vec<cpl_items::diag::Msg>>,
}
impl Query for OwnCheck {
    type Key = (Scope, Build, bool);
    type Value = Shared<OwnErrors>;
    const NAME: &'static str = "own_check";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let view = crate::inputs::OwnView(&*d);
        let (owner, mut said) = match scope {
            Scope::Std => {
                let (groups, globals) = groups(db, scope, build, *tops)?;
                let owner = owners(&groups);
                let funcs = groups.iter().flat_map(|(_, l)| l.iter()).collect();
                (
                    owner,
                    cpl_own::check_of(&view, db.log(), funcs, &globals, &|_| true),
                )
            }
            Scope::Program(_) => {
                let roots = roots(db, scope)?;
                let mut owner = BTreeMap::new();
                for g in &roots {
                    let key = (scope.clone(), build.clone(), *tops, *g);
                    for k in db.get::<GroupKeys>(&key)?.0.iter() {
                        owner.entry(k.clone()).or_insert(*g);
                    }
                }
                let mut said = Vec::new();
                for g in &roots {
                    let key = (scope.clone(), build.clone(), *tops, *g);
                    let got = db.get::<OwnGroup>(&key)?;
                    let mine = |k: &FuncKey| owner.get(k).is_some_and(|o| o == g);
                    said.extend((got.0.iter()).filter(|(_, k, _)| mine(k)).cloned());
                }
                (owner, said)
            }
        };
        cpl_own::in_order(&view, &mut said);
        for (_, k, m) in &said {
            let log = db.log();
            cpl_base::ev!(
                log,
                Own,
                Debug,
                "lend.error",
                body = db.shown(k).text(),
                code = m.code.0,
                text = &m.text
            );
        }
        let mut errors: BTreeMap<_, Vec<_>> = Default::default();
        for (_, k, m) in said {
            errors
                .entry(owner.get(&k).copied().flatten())
                .or_default()
                .push(m);
        }
        Ok(Shared(Arc::new(OwnErrors { errors })))
    }
}

/// `own_group(scope, build, tops, g)`: the ownership errors of fn `g`'s group of bodies (`None`:
/// the top level's), checked with every group it reaches, each with its pass ([`cpl_own::check_of`]).
pub struct OwnGroup;
impl Query for OwnGroup {
    type Key = (Scope, Build, bool, Option<FnId>);
    type Value = GroupErrors;
    const NAME: &'static str = "own_group";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, g): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        let roots = roots(db, scope)?;
        let place: BTreeMap<Option<FnId>, usize> =
            roots.iter().enumerate().map(|(i, r)| (*r, i)).collect();
        let of = |g: Option<FnId>| db.get::<GroupFuncs>(&(scope.clone(), build.clone(), *tops, g));
        let mine = of(*g)?;
        let own: BTreeSet<FuncKey> = mine.0.funcs.iter().map(|f| f.key.clone()).collect();
        // The groups `g` reaches, in declaration order: those whose fns its bodies call or
        // hold, and the top level's when a body names a global.
        let mut reached: BTreeMap<usize, Shared<Group>> = BTreeMap::new();
        let mut queue = vec![*g];
        while let Some(at) = queue.pop() {
            let Some(&i) = place.get(&at) else { continue };
            if reached.contains_key(&i) {
                continue;
            }
            let got = if at == *g { mine.clone() } else { of(at)? };
            queue.extend(got.0.next.iter().copied());
            reached.insert(i, got);
        }
        let funcs = reached.values().flat_map(|r| r.0.funcs.iter()).collect();
        let view = crate::inputs::OwnView(&*d);
        let globals = &mine.0.globals;
        let said = cpl_own::check_of(&view, db.log(), funcs, globals, &|k| own.contains(k));
        Ok(GroupErrors(Arc::new(said)))
    }
}

/// `group_keys(scope, build, tops, g)`: the bodies of fn `g`'s group (`None`: the top level's),
/// cut off by value, so which group owns a body is read without the bodies.
pub struct GroupKeys;
impl Query for GroupKeys {
    type Key = (Scope, Build, bool, Option<FnId>);
    type Value = Shared<Vec<FuncKey>>;
    const NAME: &'static str = "group_keys";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, g): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let got = db.get::<GroupFuncs>(&(scope.clone(), build.clone(), *tops, *g))?;
        Ok(Shared(Arc::new(
            got.0.funcs.iter().map(|f| f.key.clone()).collect(),
        )))
    }
}

/// `group_funcs(scope, build, tops, g)`: fn `g`'s group of bodies, marked, with the globals
/// they are checked against and the groups they reach, cut off by value.
pub struct GroupFuncs;
impl Query for GroupFuncs {
    type Key = (Scope, Build, bool, Option<FnId>);
    type Value = Shared<Group>;
    const NAME: &'static str = "group_funcs";
    const STAGE: Topic = Topic::Own;
    fn compute(
        db: &Computing<Self>,
        (scope, build, tops, g): &Self::Key,
    ) -> Result<Self::Value, DbError> {
        let (mut funcs, globals) = group(db, scope, build, *tops, *g)?;
        let mut fns = BTreeSet::new();
        funcs.iter().for_each(|f| callees(f, &mut fns));
        let mut next: BTreeSet<Option<FnId>> = fns.into_iter().map(Some).collect();
        if matches!(scope, Scope::Program(_)) && crate::marks::names_a_global(&mut funcs) {
            next.insert(None);
        }
        Ok(Shared(Arc::new(Group {
            funcs,
            globals,
            next,
        })))
    }
}

/// A group of bodies, as [`GroupFuncs`] answers it.
#[derive(PartialEq)]
pub struct Group {
    funcs: Vec<cpl_ir::ir::Func<Ty>>,
    globals: Vec<cpl_ir::ir::GlobalDecl<Ty>>,
    next: BTreeSet<Option<FnId>>,
}
impl cpl_base::show::Show for Group {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("bodies", self.funcs.len());
    }
}

/// One group's ownership errors, each with its pass and body.
#[derive(Clone, PartialEq)]
pub struct GroupErrors(pub Arc<Vec<(u8, FuncKey, cpl_items::diag::Msg)>>);
impl Eq for GroupErrors {}
impl cpl_base::show::Show for GroupErrors {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("errors", self.0.len());
    }
}

/// The groups of `scope`'s bodies in declaration order: a program's top level, then each fn
/// said alone; std's fns.
fn roots(db: &Db, scope: &Scope) -> Result<Vec<Option<FnId>>, DbError> {
    let d = declared(db, scope)?;
    let std = db.get::<StdDeclared>(&())?.0;
    Ok(match scope {
        Scope::Program(_) => std::iter::once(None)
            .chain(
                (d.fns.ids())
                    .filter(|g| !std.fns.has(*g) && answered_alone(&*d, *g))
                    .map(Some),
            )
            .collect(),
        Scope::Std => std
            .fns
            .ids()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(Some)
            .collect(),
    })
}

/// Group `g`'s bodies, marked, and the globals they are checked against.
#[allow(clippy::type_complexity)]
fn group(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
    g: Option<FnId>,
) -> Result<(Vec<cpl_ir::ir::Func<Ty>>, Vec<cpl_ir::ir::GlobalDecl<Ty>>), DbError> {
    let top = match scope {
        Scope::Program(root) => Some(db.get::<MarkedTop>(&(root.clone(), build.clone()))?),
        Scope::Std => None,
    };
    let globals = top.as_ref().map_or_else(Vec::new, |t| t.0.globals.clone());
    let funcs = match (g, &top) {
        (None, Some(t)) => t.0.funcs.clone(),
        (None, None) => Vec::new(),
        (Some(g), _) => {
            let m = marked(db, &(scope.clone(), build.clone(), tops, g))?;
            m.map(|(group, _)| group).unwrap_or_default()
        }
    };
    Ok((funcs, globals))
}

/// Every group of `scope`, whole, as std's own check reads them.
#[allow(clippy::type_complexity)]
fn groups(
    db: &Db,
    scope: &Scope,
    build: &Build,
    tops: bool,
) -> Result<
    (
        Vec<(Option<FnId>, Vec<cpl_ir::ir::Func<Ty>>)>,
        Vec<cpl_ir::ir::GlobalDecl<Ty>>,
    ),
    DbError,
> {
    let mut out = Vec::new();
    let mut globals = Vec::new();
    for g in roots(db, scope)? {
        let (funcs, gs) = group(db, scope, build, tops, g)?;
        globals = gs;
        out.push((g, funcs));
    }
    Ok((out, globals))
}

/// Each body's group: the first that holds it.
fn owners(groups: &[(Option<FnId>, Vec<cpl_ir::ir::Func<Ty>>)]) -> BTreeMap<FuncKey, Option<FnId>> {
    let mut owner = BTreeMap::new();
    for (g, l) in groups {
        for f in l {
            owner.entry(f.key.clone()).or_insert(*g);
        }
    }
    owner
}

/// The declared fns body `f` calls or holds as a value, in a type or a closed set.
fn callees(f: &cpl_ir::ir::Func<Ty>, out: &mut BTreeSet<FnId>) {
    use cpl_ty::walk::Part;
    cpl_ir::ir::visit_exprs(f, &mut |e| {
        if let EK::Call(Target::Fn(r), ..) = &e.kind {
            out.insert(r.decl);
        }
        held(Part::Ty(&e.ty), out);
    });
    walks(&f.body, out);
    let (mut tys, mut sets) = (Vec::new(), Vec::new());
    cpl_ir::ir::visit_types(f, &mut |t| tys.push(t), &mut |s| sets.push(s));
    tys.into_iter().for_each(|t| held(Part::Ty(t), out));
    sets.into_iter().for_each(|s| held(Part::Set(s), out));
}

/// The declared fns a `for` in `ss` walks: a generator's body is reached, not called.
fn walks(ss: &[cpl_ir::ir::Stmt<Ty>], out: &mut BTreeSet<FnId>) {
    use cpl_ir::ir::Stmt;
    for s in ss {
        if let Stmt::Region { target, body, .. } = s {
            if let Target::Fn(r) = target {
                out.insert(r.decl);
            }
            walks(body, out);
        } else if let Stmt::If(_, x, y) | Stmt::Loop(x, y, _) = s {
            walks(x, out);
            walks(y, out);
        } else if let Stmt::Switch(_, arms) = s {
            arms.iter().for_each(|a| walks(a, out));
        }
    }
}

/// The declared fns a type or set holds as values, its closed sets' members too.
fn held(p: cpl_ty::walk::Part<'_>, out: &mut BTreeSet<FnId>) {
    use cpl_ty::walk::Part;
    let clo = |c: &CloRef, out: &mut BTreeSet<FnId>| {
        if let CloRef::Item(r) = c {
            out.insert(r.decl);
        }
        c.each_part(&mut |p| held(p, out));
    };
    match p {
        Part::Ty(Ty::Clo(c)) => clo(c, out),
        Part::Ty(t) => t.each_part(&mut |p| held(p, out)),
        Part::Set(cpl_ty::ty::SetTy::Closed(ms)) => {
            for m in ms {
                match m {
                    cpl_ty::ty::Member::Clo(c) => clo(c, out),
                    cpl_ty::ty::Member::Sub(s) => held(Part::Set(s), out),
                }
            }
        }
        Part::Set(_) => {}
    }
}
