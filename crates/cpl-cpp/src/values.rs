//! The copy and release of values in C++ (R1): storage is a handle (`cpl_raw`), and ownership
//! says which value releases it, so a copy or release of a value holding storage is code the
//! emitter writes, never a C++ constructor or destructor.

use crate::tokens::{c, text, Name, Tok, C};
use crate::Emit;
use cpl_ir::ir::{Arg, Expr, Func, Hands, Place, Stmt, EK};
use cpl_ir::layout::Shape;
use cpl_ir::prog::CTy;
use cpl_ir::run::Stack;
use std::collections::{BTreeMap, BTreeSet};

/// Fn `f`'s stack guard, for a checked call (`Stack::checked`): its check takes its own words
/// and its unchecked calls' deepest chain, and it keeps only its own while it runs.
pub(crate) fn frame_guard(stack: &Stack, f: usize) -> Option<C> {
    let (words, chain) = (stack.words(f), stack.chain(f));
    let kept = if chain == 0 {
        C::default()
    } else {
        c!("- {}", crate::tokens::text(format!("{chain}ULL")))
    };
    let room = crate::tokens::text(format!("{}ULL", words + chain));
    let mut s = C::default();
    stmt!(
        s,
        "cpl_frame cpl_fr{{cpl_sp}}; cpl_sp = cpl_stack_enter(cpl_sp, {}, CPL_STACK_ROOM){};",
        room,
        kept
    );
    stack.checked(f).then_some(s)
}

/// A union's C++ body: the tag, then one member's payload in storage shared by all of them, as
/// the layout table lays it out. It copies as bits: `cpl_clone` and `cpl_drop` reach the member
/// its tag names.
pub(crate) fn tagged(n: &C, ms: &[C]) -> C {
    if ms.is_empty() {
        return "int64_t tag;".into();
    }
    let mut b = C::default();
    let (m, v) = (
        |i: usize| text(format!("M{i}")),
        |i: usize| text(format!("v{i}")),
    );
    let mut vs = C::default();
    for (i, t) in ms.iter().enumerate() {
        b.push(c!("using {} = {};", m(i), t));
        vs.push(c!("{} {};", m(i), v(i)));
    }
    b.push(c!(
        "int64_t tag; union {{ {} }}; {}() : tag(0), v0() {{}}",
        vs,
        n
    ));
    for i in 0..ms.len() {
        let make = text(format!("m{i}"));
        b.push(c!(
            "static {} {}(const {}& x) {{ {} u; u.tag = {}; new (&u.{}) {}(x); return u; }}",
            n,
            make,
            m(i),
            n,
            text(i),
            v(i),
            m(i)
        ));
    }
    b
}

/// Use one C++ name for identical aggregate definitions with the same
/// ownership convention. The IR still has a layout for every source type.
#[derive(Default)]
struct Aggregates {
    first: BTreeMap<(bool, Vec<Option<Tok>>), Name>,
    aliases: BTreeMap<Name, Name>,
}

impl Aggregates {
    fn rename(&self, c: &mut C) {
        for token in &mut c.0 {
            if let Tok::Name(n) = token {
                *n = self.aliases.get(n).copied().unwrap_or(*n);
            }
        }
    }

    fn insert(&mut self, name: &C, definition: &mut C, stores: bool) -> bool {
        let [Tok::Name(n)] = name.0[..] else {
            unreachable!("an aggregate has one generated name")
        };
        self.rename(definition);
        // Only the type's own name can vary, including in constructors.
        let key = definition
            .0
            .iter()
            .map(|t| (*t != Tok::Name(n)).then(|| t.clone()))
            .collect();
        let other = *self.first.entry((stores, key)).or_insert(n);
        if other == n {
            return true;
        }
        self.aliases.insert(n, other);
        false
    }

    /// A field can mention a later type through storage or a pointer.
    /// Resolve those names too, declaring only types used before definition.
    fn forward(&self, types: &mut [C]) -> C {
        let mut declared = BTreeSet::new();
        let mut forward = C::default();
        for def in types {
            self.rename(def);
            // Every definition starts with `struct NAME`.
            let mut names = def.0.iter().filter_map(|t| match t {
                Tok::Name(n) => Some(*n),
                Tok::Word(_)
                | Tok::Punct(_)
                | Tok::Lit(_)
                | Tok::Pre(_)
                | Tok::Nl
                | Tok::Comment(_) => None,
            });
            declared.extend(names.next());
            for n in names {
                if declared.insert(n) {
                    stmt!(forward, "struct {};", n);
                }
            }
        }
        forward
    }
}

#[test]
fn shared_aggregates_resolve_forward_references_and_keep_distinct_owners() {
    let mut types = Aggregates::default();
    let [a, b, c, d, e] = [0, 1, 2, 3, 4].map(Name::Struct);
    let mut early = c!("struct {} {{ {}* f0; }};", a, c);
    let mut first = c!("struct {} {{ int f0; }};", b);
    assert!(types.insert(&a.into(), &mut early, false));
    assert!(types.insert(&b.into(), &mut first, false));
    let mut same = c!("struct {} {{ int f0; }};", c);
    assert!(!types.insert(&c.into(), &mut same, false));
    let mut owner = c!("struct {} {{ int f0; }};", d);
    assert!(types.insert(&d.into(), &mut owner, true));
    let mut other = c!("struct {} {{ bool f0; }};", e);
    assert!(types.insert(&e.into(), &mut other, false));
    let mut defs = [early, first, owner, other];
    let mut expected = C::default();
    stmt!(expected, "struct {};", b);
    assert_eq!(types.forward(&mut defs), expected);
    assert_eq!(defs[0], c!("struct {} {{ {}* f0; }};", a, b));
}

/// The C++ type of each named struct, closure and fn value, its fields and members in the order,
/// and with the tag where, the IR's layout table puts them.
pub(crate) fn type_defs(e: &mut Emit) -> Vec<C> {
    let p = e.p;
    let mut lays = std::mem::take(&mut e.lays);
    let mut aggregates = Aggregates::default();
    let mut types = Vec::new();
    for t in std::mem::take(&mut e.order) {
        let n = &e.names[&t];
        let l = lays.of(p, &t) as usize;
        let part = |m: u32| &e.names[&lays.ty[m as usize]];
        let mut s = C::default();
        match &lays.shape[l] {
            Shape::Union(ms) => {
                let ms: Vec<C> = ms.iter().map(|m| part(*m).clone()).collect();
                stmt!(s, "struct {} {{ {} }};", n, tagged(n, &ms));
            }
            Shape::Struct(fs) => {
                let mut b = C::default();
                for (i, (_, f)) in fs.iter().enumerate() {
                    b.push(c!("{} {};", part(*f), text(format!("f{i}"))));
                }
                stmt!(s, "struct {} {{ {} }};", n, b);
            }
            // A struct, closure or fn value laid out as a word or nothing has no parts.
            Shape::Zero | Shape::Word | Shape::Handle => stmt!(s, "struct {} {{ }};", n),
        }
        if aggregates.insert(n, &mut s, e.stores(&t)) {
            types.push(s);
            e.order.push(t);
        }
    }
    e.lays = lays;
    for name in e.names.values_mut() {
        aggregates.rename(name);
    }
    let forward = aggregates.forward(&mut types);
    types.insert(0, forward);
    types
}

/// Copy and release of each type holding storage, all declared first: types reach each other
/// through storage.
pub(crate) fn glue(e: &mut Emit, types: &mut Vec<C>) {
    let glued: Vec<CTy> = (e.order.iter())
        .filter(|t| matches!(t, CTy::Struct(..) | CTy::Clo(_) | CTy::Fn(..)) && e.stores(t))
        .cloned()
        .collect();
    for t in &glued {
        let n = &e.names[t];
        let mut s = C::default();
        stmt!(
            s,
            "template <> struct cpl_plain<{}> : std::false_type {{}}; static {} cpl_clone(const {}& x); static void cpl_drop({}& x);",
            n, n, n, n
        );
        types.push(s);
    }
    for t in &glued {
        let n = &e.names[t];
        let l = e.lays.of(e.p, t) as usize;
        let each = |k: usize, f: &dyn Fn(usize) -> C| {
            let mut c = C::default();
            (0..k).for_each(|i| c.push(f(i)));
            c
        };
        let (clone, drop) = match &e.lays.shape[l] {
            Shape::Union(ms) => {
                let arm = |f: &dyn Fn(usize) -> C| {
                    let arms = each(ms.len(), &|i| c!("case {}: {} break;", text(i), f(i)));
                    c!("switch (x.tag) {{ {} }}", arms)
                };
                (
                    arm(&|i| text(format!("c.v{i} = cpl_clone(x.v{i});"))),
                    arm(&|i| text(format!("cpl_drop(x.v{i});"))),
                )
            }
            Shape::Struct(fs) => (
                each(fs.len(), &|i| text(format!("c.f{i} = cpl_clone(x.f{i});"))),
                each(fs.len(), &|i| text(format!("cpl_drop(x.f{i});"))),
            ),
            Shape::Zero | Shape::Word | Shape::Handle => (C::default(), C::default()),
        };
        let mut s = C::default();
        stmt!(
            s,
            "static {} cpl_clone(const {}& x) {{ {} c = x; {} return c; }}",
            n,
            n,
            n,
            clone
        );
        stmt!(s, "static void cpl_drop({}& x) {{ {} }}", n, drop);
        types.push(s);
    }
}

/// The release of the locals `f` owns when it leaves, on every way out (`Func::drops`). A local
/// that is no param and that the body never `named` holds its empty value, so releases nothing.
pub(crate) fn releases(f: &Func<CTy>, used: &BTreeSet<usize>) -> C {
    let mut drops = Vec::new();
    for l in f.drops.iter() {
        if used.contains(l) || f.params.iter().any(|(p, _)| p == l) {
            drops.push(C::from(Name::Local(*l)));
        }
    }
    let mut s = C::default();
    if !drops.is_empty() {
        stmt!(
            s,
            "auto cpl_rel = cpl_release({});",
            crate::tokens::joined(&drops, ",")
        );
    }
    s
}

impl<'a> Emit<'a> {
    /// Whether a value of `t` holds storage, so copies and releases it cell by cell.
    pub(crate) fn stores(&self, t: &CTy) -> bool {
        cpl_ir::prog::stores(&|s| self.p.parts(s), &|k| Some(self.p.captures(k)), t)
    }
    /// A call's arguments: a param the callee takes by reference (lent or viewed) is given the
    /// caller's value where it is, and the caller still releases it.
    pub(crate) fn call_args(&self, f: usize, args: &[Arg<CTy>]) -> C {
        let g = &self.funcs[f];
        let by_ref = |k: usize| {
            g.views.get(k).copied().unwrap_or(false)
                || g.params.get(k).is_some_and(|(_, m)| m.lent())
        };
        let args: Vec<C> = (args.iter().enumerate())
            .map(|(k, a)| match (a, by_ref(k)) {
                (
                    Arg::Value(Expr {
                        kind: EK::Copy(p) | EK::Move(p),
                        ..
                    }),
                    true,
                ) => self.place(p),
                (Arg::Value(_) | Arg::View(_) | Arg::Lend(_), _) => self.arg(a),
            })
            .collect();
        crate::tokens::joined(&args, ",")
    }
    /// A yielded item: a lent one (`yields lends`) is the generator's value itself, which the
    /// caller never releases.
    pub(crate) fn item(&self, e: &Expr<CTy>) -> C {
        match self.hands.get() {
            Some(Hands::Lent) => self.borrowed(e),
            Some(Hands::Owned | Hands::Cell | Hands::Steered) | None => self.expr(e),
        }
    }
    /// `e` read where its parts are: a copy is the place copied, and a struct of copies holds
    /// the places, so nothing in it is the reader's to release.
    pub(crate) fn borrowed(&self, e: &Expr<CTy>) -> C {
        if let EK::Copy(p) = &e.kind {
            return self.place(p);
        }
        let plain_fields =
            (self.fields(&e.ty)).is_some_and(|fs| !fs.iter().any(|f| matches!(f, CTy::Lent(_))));
        if let (EK::MakeStruct(xs), true) = (&e.kind, plain_fields) {
            let xs: Vec<C> = xs.iter().map(|x| self.borrowed(x)).collect();
            return c!(
                "{}{{{}}}",
                &self.names[&e.ty],
                crate::tokens::joined(&xs, ",")
            );
        }
        self.expr(e)
    }
    /// Starts printing `f`: what its statements read of it.
    pub(crate) fn enter(&self, f: &'a Func<CTy>) {
        self.origins.set(&f.origins);
        self.locals.set(&f.locals);
        self.drops.set(&f.drops);
        self.lent.set(&f.lent);
        self.hands.set(f.region.as_ref().map(|(h, _)| *h));
    }
    /// A value assigned to place `p`: a lent local holds the value's bits.
    pub(crate) fn assigned(&self, p: &Place, e: &Expr<CTy>) -> C {
        if let Place::Local(l) = p {
            return self.bound(*l, e);
        }
        self.expr(e)
    }
    /// A value bound to local `l`: a lent local holds the value's bits (`Func::lent`).
    pub(crate) fn bound(&self, l: usize, e: &Expr<CTy>) -> C {
        match self.lent.get().get(l) {
            Some(true) => self.borrowed(e),
            Some(false) | None => self.expr(e),
        }
    }
    /// The head of a loop body given an owned item: each turn releases its own when it leaves.
    pub(crate) fn item_release(&self, var: usize, lend: bool) -> C {
        let mut head = C::default();
        if !lend && self.drops.get().contains(&var) {
            let l = crate::tokens::Name::Local(var);
            stmt!(head, "auto cpl_item = cpl_release({});", l);
        }
        head
    }
}

/// The declarations of `f`'s locals other than its params. A Unit value has no bits, so a Unit
/// local gets none unless a place names it other than as a whole value read or written
/// (`named_units`): a reference or an address needs one. A local the body's C++ never `named`
/// gets none either.
pub(crate) fn local_decls(e: &Emit, f: &Func<CTy>, used: &BTreeSet<usize>) -> C {
    let units = named_units(f);
    let locals = f.locals.iter().enumerate().filter_map(|(l, t)| {
        let bits = *t != CTy::Unit || units.contains(&l);
        (bits && used.contains(&l) && !f.params.iter().any(|(p, _)| *p == l))
            .then(|| (Name::Local(l), &e.names[t]))
    });
    declarations(locals, "")
}

pub(crate) fn global_decls<'a>(e: &Emit, bodies: impl Iterator<Item = &'a C>) -> C {
    let mut used = BTreeSet::new();
    for token in bodies.flat_map(|body| &body.0) {
        if let Tok::Name(Name::Global(i)) = token {
            used.insert(*i);
        }
    }
    let globals = used
        .into_iter()
        .map(|i| (Name::Global(i), &e.names[&e.p.globals[i]]));
    declarations(globals, "static")
}

/// Group by the emitted type in first-use order. The star in a pointer
/// declaration belongs to the individual name, so keep pointers separate.
fn declarations<'a>(vars: impl Iterator<Item = (Name, &'a C)>, storage: &str) -> C {
    let mut s = C::default();
    let mut index = BTreeMap::new();
    let mut groups = Vec::new();
    for (name, ty) in vars {
        if matches!(ty.0.last(), Some(Tok::Punct(p)) if p == "*") {
            stmt!(s, "{} {} {}{{}};", storage, ty, name);
            continue;
        }
        let group = *index.entry(&ty.0).or_insert_with(|| {
            groups.push((ty, Vec::new()));
            groups.len() - 1
        });
        groups[group].1.push(c!("{}{{}}", name));
    }
    for (ty, vars) in groups {
        stmt!(
            s,
            "{} {} {};",
            storage,
            ty,
            crate::tokens::joined(&vars, ",")
        );
    }
    s
}

#[test]
fn grouped_declarations_keep_a_star_for_each_pointer() {
    let [a, b, c, d] = [0, 1, 2, 3].map(Name::Global);
    let int = C::from("int");
    let ptr = C::from("int*");
    let vars = [(a, &int), (b, &ptr), (c, &int), (d, &ptr)];
    let mut expected = C::default();
    stmt!(expected, "static int* {}{{}};", b);
    stmt!(expected, "static int* {}{{}};", d);
    stmt!(expected, "static int {}{{}}, {}{{}};", a, c);
    assert_eq!(declarations(vars.into_iter(), "static"), expected);
}

impl Emit<'_> {
    /// A Unit value bound or assigned: it has no bits, so only what makes it runs.
    pub(crate) fn effect(&self, e: &Expr<CTy>) -> C {
        let mut s = C::default();
        if !matches!(e.kind, EK::Unit | EK::Copy(_) | EK::Move(_)) {
            stmt!(s, "{};", self.expr(e));
        }
        s
    }
}

/// The Unit locals of `f` some place names other than as a whole value read or written.
fn named_units(f: &Func<CTy>) -> BTreeSet<usize> {
    fn block(b: &[Stmt<CTy>], out: &mut BTreeSet<usize>) {
        for s in b {
            match s {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(_, e) | Stmt::Expr(e) | Stmt::Yield(e) | Stmt::Fact(e) => {
                    named_ex(e, out)
                }
                Stmt::Return(e) => e.iter().for_each(|e| named_ex(e, out)),
                Stmt::Assign(p, e) => {
                    if !matches!(p, Place::Local(_)) {
                        out.extend(named_root(p));
                    }
                    named_ex(e, out);
                }
                Stmt::Check { cond, .. } => named_ex(cond, out),
                Stmt::If(c, a, b2) => {
                    named_ex(c, out);
                    block(a, out);
                    block(b2, out);
                }
                Stmt::Loop(a, b2, _) => {
                    block(a, out);
                    block(b2, out);
                }
                Stmt::Switch(c, arms) => {
                    named_ex(c, out);
                    arms.iter().for_each(|a| block(a, out));
                }
                Stmt::Region { args, body, .. } => {
                    args.iter().for_each(|a| named_arg(a, out));
                    block(body, out);
                }
                Stmt::Event(ev) => ev.vals.iter().for_each(|x| named_ex(x, out)),
                Stmt::LendOut(p) | Stmt::Drop(p) => out.extend(named_root(p)),
                Stmt::Break | Stmt::Continue => {}
            }
        }
    }
    let mut out: BTreeSet<usize> = f.drops.iter().copied().collect();
    block(&f.body, &mut out);
    out
}

/// The local a place starts from.
fn named_root(p: &Place) -> Option<usize> {
    match p {
        Place::Walked(gen, ..) => match *gen {},
        Place::Local(l) => Some(*l),
        Place::Global(_) => None,
        Place::Named(c) => match *c {},
        Place::Field(b, _)
        | Place::Variant(b, _)
        | Place::Deref(b)
        | Place::Through(b)
        | Place::Slot(b, _) => named_root(b),
    }
}

/// `named_units` of an argument: a place passed by reference is named.
fn named_arg(a: &Arg<CTy>, out: &mut BTreeSet<usize>) {
    match a {
        Arg::Value(x) => named_ex(x, out),
        Arg::View(p) | Arg::Lend(p) => out.extend(named_root(p)),
    }
}

/// `named_units` of an expression: a part of a place, an address, a pass or a read names it.
fn named_ex(e: &Expr<CTy>, out: &mut BTreeSet<usize>) {
    match &e.kind {
        EK::WalkBuild { gen, .. } => match *gen {},
        EK::Kept(gen, ..) => match *gen {},
        EK::AddrOf(p) | EK::Lent(p) | EK::Tag(p) | EK::Pass(p, ..) => out.extend(named_root(p)),
        EK::Copy(p) | EK::Move(p) => out.extend(named_root(p)),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| named_ex(x, out)),
        EK::MakeUnion(_, x) | EK::Inject(x) | EK::Widen(x) => named_ex(x, out),
        EK::Call(_, args, _) | EK::Intr(_, args, _) => args.iter().for_each(|a| named_arg(a, out)),
        EK::CallValue(c, args, _) => {
            named_ex(c, out);
            args.iter().for_each(|a| named_arg(a, out));
        }
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Unit
        | EK::Text(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::HasBound(..) => {}
    }
}

impl Emit<'_> {
    /// An argument as C++: a value, or the place a view or lend passes.
    pub(crate) fn arg(&self, a: &Arg<CTy>) -> C {
        match a {
            Arg::Value(v) => self.expr(v),
            Arg::View(p) | Arg::Lend(p) => self.place(p),
        }
    }
}
