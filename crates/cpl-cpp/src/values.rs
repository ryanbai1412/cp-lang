//! The copy and release of values in C++ (R1): storage is a handle (`cpl_raw`), and ownership
//! says which value releases it, so a copy or release of a value holding storage is code the
//! emitter writes, never a C++ constructor or destructor.

use crate::Emit;
use cpl_ir::ir::{Arg, Expr, Func, Hands, Place, Stmt, EK};
use cpl_ir::layout::Shape;
use cpl_ir::prog::CTy;
use cpl_ir::run::Stack;
use std::collections::BTreeSet;

/// Fn `f`'s stack guard, for a checked call (`Stack::checked`): its check takes its own words
/// and its unchecked calls' deepest chain, and it keeps only its own while it runs.
pub(crate) fn frame_guard(stack: &Stack, f: usize) -> Option<String> {
    let (words, chain) = (stack.words(f), stack.chain(f));
    let kept = if chain == 0 {
        String::new()
    } else {
        format!(" - {chain}ULL")
    };
    (stack.checked(f)).then(|| {
        format!(
            "    cpl_frame cpl_fr{{cpl_sp}}; cpl_sp = cpl_stack_enter(cpl_sp, {}ULL, CPL_STACK_ROOM){kept};",
            words + chain
        )
    })
}

/// GLUE: storage and the copy and release of a value (R1). A plain value copies its bits and
/// releases nothing; storage and each type holding it (`emit`) copy and release cell by cell.
/// Ownership says which value releases storage (`Stmt::Drop`, `Func::drops`, run by
/// `cpl_exit`); a lent copy shares the cells and releases nothing, and a release leaves its
/// value empty.
pub(crate) const GLUE_RAW: &str = r#"template <class T> static T cpl_clone(const T& x) { return x; }
template <class T> static void cpl_drop(T&) {}
// Whether a cell copies as its bytes: every type the emitter gives no copy of its own.
template <class T> struct cpl_plain : std::is_trivially_copyable<T> {};
template <class T> struct cpl_raw;
template <class T> struct cpl_plain<cpl_raw<T>> : std::false_type {};
template <class T> struct cpl_raw {
    T* p = nullptr; int64_t n = 0;
    cpl_raw() = default;
    explicit cpl_raw(int64_t k) : p(k ? new T[k]() : nullptr), n(k) {}
    // Cells the caller fills before reading any.
    cpl_raw(int64_t k, std::nullptr_t) : p(k ? new T[k] : nullptr), n(k) {}
    cpl_raw(int64_t k, T x) : cpl_raw(k) { for (int64_t i = 1; i < k; i++) p[i] = cpl_clone(x); if (k) p[0] = x; else cpl_drop(x); }
    static cpl_raw of(const char* s, int64_t k) { cpl_raw r(k); for (int64_t i = 0; i < k; i++) r.p[i] = (T)(unsigned char)s[i]; return r; }
    T& operator[](int64_t i) const { return p[i]; }
    int64_t size() const { return n; }
    T* data() const { return p; }
};
template <class T> static cpl_raw<T> cpl_clone(const cpl_raw<T>& r) {
    cpl_raw<T> c(r.n, nullptr);
    if constexpr (cpl_plain<T>::value) { if (r.n) memcpy((void*)c.p, (const void*)r.p, (size_t)r.n * sizeof(T)); }
    else for (int64_t i = 0; i < r.n; i++) c.p[i] = cpl_clone(r.p[i]);
    return c;
}
template <class T> static void cpl_drop(cpl_raw<T>& r) { if constexpr (!cpl_plain<T>::value) for (int64_t i = 0; i < r.n; i++) cpl_drop(r.p[i]); delete[] r.p; r = {}; }
// A lent value: its owner's bits, which it never copies or releases (`cpl_clone` and `cpl_drop`
// have no case of their own for it).
template <class T> struct cpl_lent { T v; };
template <class F> struct cpl_exit { F f; ~cpl_exit() { f(); } };
template <class F> cpl_exit(F) -> cpl_exit<F>;
"#;

/// A union's C++ body: the tag, then one member's payload in storage shared by all of them, as
/// the layout table lays it out. It copies as bits: `cpl_clone` and `cpl_drop` reach the member
/// its tag names.
pub(crate) fn tagged(n: &str, ms: &[String]) -> String {
    if ms.is_empty() {
        return "int64_t tag;".to_string();
    }
    let mut b = String::new();
    for (i, m) in ms.iter().enumerate() {
        put!(b, "using M{i} = {m}; ");
    }
    let vs: Vec<String> = (0..ms.len()).map(|i| format!("M{i} v{i};")).collect();
    put!(
        b,
        "int64_t tag; union {{ {} }}; {n}() : tag(0), v0() {{}}",
        vs.join(" ")
    );
    for i in 0..ms.len() {
        put!(b, " static {n} m{i}(const M{i}& x) {{ {n} u; u.tag = {i}; new (&u.v{i}) M{i}(x); return u; }}");
    }
    b
}

/// The C++ type of each named struct, closure and fn value, its fields and members in the order,
/// and with the tag where, the IR's layout table puts them.
pub(crate) fn type_defs(e: &mut Emit, s: &mut String) {
    let p = e.p;
    let mut lays = std::mem::take(&mut e.lays);
    for t in e.order.clone() {
        if !matches!(t, CTy::Struct(..) | CTy::Clo(_) | CTy::Fn(..)) {
            continue;
        }
        let n = e.names[&t].clone();
        let l = lays.of(p, &t) as usize;
        let part = |m: u32| e.names[&lays.ty[m as usize]].clone();
        match &lays.shape[l] {
            Shape::Union(ms) => {
                let ms: Vec<String> = ms.iter().map(|m| part(*m)).collect();
                put_line!(s, "struct {n} {{ {} }};", tagged(&n, &ms));
            }
            Shape::Struct(fs) => {
                let fs: Vec<String> = (fs.iter().enumerate())
                    .map(|(i, (_, f))| format!("{} f{i};", part(*f)))
                    .collect();
                put_line!(s, "{}", crate::with_parts(&n, &fs));
            }
            // A struct, closure or fn value laid out as a word or nothing has no parts.
            Shape::Zero | Shape::Word | Shape::Handle => put_line!(s, "{}", crate::no_parts(&n)),
        }
    }
    e.lays = lays;
}

/// Copy and release of each type holding storage, all declared first: types reach each other
/// through storage.
pub(crate) fn glue(e: &mut Emit, s: &mut String) {
    let glued: Vec<CTy> = (e.order.iter())
        .filter(|t| matches!(t, CTy::Struct(..) | CTy::Clo(_) | CTy::Fn(..)) && e.stores(t))
        .cloned()
        .collect();
    for t in &glued {
        let n = &e.names[t];
        put_line!(
            s,
            "template <> struct cpl_plain<{n}> : std::false_type {{}}; static {n} cpl_clone(const {n}& x); static void cpl_drop({n}& x);"
        );
    }
    for t in &glued {
        let n = e.names[t].clone();
        let l = e.lays.of(e.p, t) as usize;
        let each =
            |k: usize, f: &dyn Fn(usize) -> String| (0..k).map(f).collect::<Vec<_>>().join(" ");
        let (clone, drop) = match &e.lays.shape[l] {
            Shape::Union(ms) => {
                let arm = |f: &dyn Fn(usize) -> String| {
                    each(ms.len(), &|i| format!("case {i}: {} break;", f(i)))
                };
                (
                    format!(
                        "switch (x.tag) {{ {} }}",
                        arm(&|i| format!("c.v{i} = cpl_clone(x.v{i});"))
                    ),
                    format!(
                        "switch (x.tag) {{ {} }}",
                        arm(&|i| format!("cpl_drop(x.v{i});"))
                    ),
                )
            }
            Shape::Struct(fs) => (
                each(fs.len(), &|i| format!("c.f{i} = cpl_clone(x.f{i});")),
                each(fs.len(), &|i| format!("cpl_drop(x.f{i});")),
            ),
            Shape::Zero | Shape::Word | Shape::Handle => (String::new(), String::new()),
        };
        put_line!(
            s,
            "static {n} cpl_clone(const {n}& x) {{ {n} c = x; {clone} return c; }}"
        );
        put_line!(s, "static void cpl_drop({n}& x) {{ {drop} }}");
    }
}

/// The release of the locals `f` owns when it leaves, on every way out (`Func::drops`). A local
/// that is no param and that the body never `named` holds its empty value, so releases nothing.
pub(crate) fn releases(f: &Func<CTy>, named: &BTreeSet<&str>) -> String {
    let ls: Vec<String> = (f.drops.iter())
        .map(|l| format!("l{l}"))
        .filter(|l| {
            named.contains(l.as_str()) || f.params.iter().any(|(p, _)| format!("l{p}") == *l)
        })
        .map(|l| format!("cpl_drop({l});"))
        .collect();
    if ls.is_empty() {
        return String::new();
    }
    format!("    cpl_exit cpl_rel{{[&] {{ {} }}}};\n", ls.join(" "))
}

impl<'a> Emit<'a> {
    /// Whether a value of `t` holds storage, so copies and releases it cell by cell.
    pub(crate) fn stores(&self, t: &CTy) -> bool {
        cpl_ir::prog::stores(&|s| self.p.parts(s), &|k| Some(self.p.captures(k)), t)
    }
    /// A call's arguments: a param the callee takes by reference (lent or viewed) is given the
    /// caller's value where it is, and the caller still releases it.
    pub(crate) fn call_args(&self, f: usize, args: &[Arg<CTy>]) -> String {
        let g = &self.funcs[f];
        let by_ref = |k: usize| {
            g.views.get(k).copied().unwrap_or(false)
                || g.params.get(k).is_some_and(|(_, m)| m.lent())
        };
        let args: Vec<String> = (args.iter().enumerate())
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
        args.join(", ")
    }
    /// A yielded item: a lent one (`yields lends`) is the generator's value itself, which the
    /// caller never releases.
    pub(crate) fn item(&self, e: &Expr<CTy>) -> String {
        match self.hands.get() {
            Some(Hands::Lent) => self.borrowed(e),
            Some(Hands::Owned | Hands::Cell) | None => self.expr(e),
        }
    }
    /// `e` read where its parts are: a copy is the place copied, and a struct of copies holds
    /// the places, so nothing in it is the reader's to release.
    pub(crate) fn borrowed(&self, e: &Expr<CTy>) -> String {
        if let EK::Copy(p) = &e.kind {
            return self.place(p);
        }
        let plain_fields =
            (self.fields(&e.ty)).is_some_and(|fs| !fs.iter().any(|f| matches!(f, CTy::Lent(_))));
        if let (EK::MakeStruct(xs), true) = (&e.kind, plain_fields) {
            let xs: Vec<String> = xs.iter().map(|x| self.borrowed(x)).collect();
            return format!("{}{{{}}}", self.names[&e.ty], xs.join(", "));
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
    /// An op's operands. One its text reads twice is given where it is when it is a copy of a
    /// place: the op only reads it, so a copy of a whole storage would be all waste.
    pub(crate) fn intr_args(&self, args: &[Arg<CTy>], text: &str) -> Vec<String> {
        let twice = text.matches("$0").count() > 1;
        (args.iter().enumerate())
            .map(|(k, a)| match a {
                Arg::Value(Expr {
                    kind: EK::Copy(p), ..
                }) if k == 0 && twice => self.place(p),
                Arg::Value(_) | Arg::View(_) | Arg::Lend(_) => self.arg(a),
            })
            .collect()
    }
    /// `text` with a cell read's result made (`$C...$D`): a copy, or for a lent result (a
    /// `lends T` read) the cell's bits in the lent type.
    pub(crate) fn cell_value(&self, text: String, t: &CTy) -> String {
        let (open, close) = if let CTy::Lent(_) = t {
            (format!("{}{{", self.names[t]), "}")
        } else {
            ("cpl_clone(".to_string(), ")")
        };
        text.replace("$C", &open).replace("$D", close)
    }
    /// A value assigned to place `p`: a lent local holds the value's bits.
    pub(crate) fn assigned(&self, p: &Place, e: &Expr<CTy>) -> String {
        if let Place::Local(l) = p {
            return self.bound(*l, e);
        }
        self.expr(e)
    }
    /// A value bound to local `l`: a lent local holds the value's bits (`Func::lent`).
    pub(crate) fn bound(&self, l: usize, e: &Expr<CTy>) -> String {
        match self.lent.get().get(l) {
            Some(true) => self.borrowed(e),
            Some(false) | None => self.expr(e),
        }
    }
    /// The head of a loop body given an owned item: each turn releases its own when it leaves.
    pub(crate) fn item_release(&self, var: usize, lend: bool, pad: &str) -> String {
        let mut head = String::new();
        if !lend && self.drops.get().contains(&var) {
            put_line!(
                head,
                "{pad}        cpl_exit cpl_item{{[&] {{ cpl_drop(l{var}); }}}};"
            );
        }
        head
    }
}

/// The declarations of `f`'s locals other than its params. A Unit value has no bits, so a Unit
/// local gets none unless a place names it other than as a whole value read or written
/// (`named_units`): a reference or an address needs one. A local the body's C++ never `named`
/// gets none either.
pub(crate) fn local_decls(e: &Emit, f: &Func<CTy>, named: &BTreeSet<&str>) -> String {
    let units = named_units(f);
    let mut s = String::new();
    for (l, t) in f.locals.iter().enumerate() {
        let bits = *t != CTy::Unit || units.contains(&l);
        let used = named.contains(format!("l{l}").as_str());
        if bits && used && !f.params.iter().any(|(p, _)| *p == l) {
            s += &format!("    {} l{l}{{}};\n", e.names[t]);
        }
    }
    s
}

impl Emit<'_> {
    /// A Unit value bound or assigned: it has no bits, so only what makes it runs.
    pub(crate) fn effect(&self, e: &Expr<CTy>, pad: &str) -> String {
        if matches!(e.kind, EK::Unit | EK::Copy(_) | EK::Move(_)) {
            return String::new();
        }
        format!("{pad}{};\n", self.expr(e))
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
    pub(crate) fn arg(&self, a: &Arg<CTy>) -> String {
        match a {
            Arg::Value(v) => self.expr(v),
            Arg::View(p) | Arg::Lend(p) => self.place(p),
        }
    }
}
