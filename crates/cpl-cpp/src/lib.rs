//! Contract 7: the C++ emitter. A printer over canonical IR: one C++ shape per
//! node kind, and no decision of its own.
use cpl_ir::ir::*;
use cpl_ir::layout::{Layouts, Shape};
use cpl_ir::ops;
use cpl_ir::prog::{CTy, Program};
use cpl_ir::run::Limits;
use std::collections::{BTreeMap, BTreeSet};

/// `put!`, then a newline.
/// One statement's tokens, its line ended (`tokens::Tok::Nl`).
macro_rules! stmt {
    ($s:expr, $($t:tt)*) => {{
        $s.push($crate::tokens::c!($($t)*));
        $s.0.push($crate::tokens::Tok::Nl);
    }};
}

/// The C++ type of a cell of Bool storage, and the part of it that is the Bool.
const BOOL_CELL: &str = "cpl_bool_cell";

/// What `break`, `continue` and `return` mean at a point in the output.
#[derive(Clone, Copy)]
struct Ctx {
    /// The innermost thing a `break` leaves: a loop, or a region body (`true`: a lender's).
    inner: Inner,
    /// Inside a region body, which is a C++ lambda: `return` cannot leave the fn directly.
    in_lambda: bool,
    /// The fn being printed is a generator or a lender.
    fn_region: bool,
}
/// What a jump leaves: the innermost loop or region body, or the fn.
#[derive(Clone, Copy)]
enum Leave {
    Break,
    Continue,
    Return,
}
#[derive(Clone, Copy)]
enum Inner {
    None,
    Loop(usize),
    Region(bool),
}

struct Emit<'a> {
    p: &'a Program,
    funcs: &'a [Func<CTy>],
    /// Generators and lenders that can reach themselves.
    recursive: Vec<bool>,
    /// Lenders that return the cell they lend (`tail_lenders`).
    tail: Vec<bool>,
    names: BTreeMap<CTy, C>,
    order: Vec<CTy>,
    /// The IR's layout table: field order, members and where the tag is.
    lays: Layouts,
    /// The bytes a cell of each storage type takes (`Layouts::cell_bytes`).
    cells: BTreeMap<CTy, i64>,
    /// The origins of the fn being printed (`Func::origins`).
    origins: std::cell::Cell<&'a [u32]>,
    /// The local types of the fn being printed (`Func::locals`).
    locals: std::cell::Cell<&'a [CTy]>,
    /// The locals the fn being printed releases when it leaves (`Func::drops`).
    drops: std::cell::Cell<&'a [usize]>,
    /// Which locals of the fn being printed hold a lent value (`Func::lent`).
    lent: std::cell::Cell<&'a [bool]>,
    /// How the fn being printed hands its caller's code a value, if it is a generator or lender.
    hands: std::cell::Cell<Option<Hands>>,
    /// The line of the user's file each origin is on: origin `o`'s is `lines[o - 1]`.
    lines: &'a [u32],
}

/// The program as C++. A trap prints the line of `lines` its origin is on.
/// The file a judge takes: the CP Lang `source` it was built from, as a comment, then `cpp`.
/// Judges refuse code that hides where it came from, so the source is never dropped; a `*/`
/// in it is broken up so the comment ends where it should.
pub fn headed(source: &str, cpp: &str) -> String {
    let body = source.replace("*/", "* /");
    let nl = if body.ends_with('\n') || body.is_empty() {
        ""
    } else {
        "\n"
    };
    format!("/*\n{body}{nl}*/\n{cpp}")
}

pub fn emit(
    p: &Program,
    funcs: &[Func<CTy>],
    lines: &[u32],
    limits: &Limits,
    style: Style,
) -> String {
    parts(p, funcs, lines, limits, style)
        .into_iter()
        .map(|(_, text)| text)
        .collect()
}

/// The C++ `emit` prints, in its order, cut into named parts: `runtime`, `types`, `globals`,
/// `prototypes`, one `fn NAME` per fn, and `main`.
pub fn parts(
    p: &Program,
    funcs: &[Func<CTy>],
    lines: &[u32],
    limits: &Limits,
    style: Style,
) -> Vec<(String, String)> {
    let mut out = sections(p, funcs, lines, limits);
    let all: Vec<&C> = out.iter().map(|(_, c)| c).collect();
    let symbols = tokens::spelling(&all, Style::Readable);
    let program: String = all
        .iter()
        .map(|c| tokens::print(c, Style::Readable, &symbols))
        .collect();
    let runtime = C::from(glue::used(&runtime(limits), &program).as_str());
    out.insert(0, ("runtime".to_string(), runtime));
    let names = tokens::spelling(&out.iter().map(|(_, c)| c).collect::<Vec<_>>(), style);
    (out.iter())
        .map(|(n, c)| (n.clone(), tokens::print(c, style, &names)))
        .collect()
}

/// The program's own C++, by part, as tokens: everything but the runtime.
fn sections(p: &Program, funcs: &[Func<CTy>], lines: &[u32], limits: &Limits) -> Vec<(String, C)> {
    let mut e = Emit::new(p, funcs, lines);
    let mut types = C::default();
    for t in &e.order {
        stmt!(types, "struct {};", &e.names[t]);
    }
    values::type_defs(&mut e, &mut types);
    values::glue(&mut e, &mut types);
    let mut out = vec![("types".to_string(), types)];
    let mut s = C::default();
    for (i, t) in p.globals.iter().enumerate() {
        stmt!(s, "static {} {}{{}};", &e.names[t], Name::Global(i));
    }
    let stack = cpl_ir::run::Stack::new(p, *limits);
    e.tail = regions::tail_lenders(funcs, &stack, &e.recursive);
    out.push(("globals".to_string(), std::mem::take(&mut s)));
    for (i, f) in funcs.iter().enumerate() {
        stmt!(s, "{};", e.sig(i, f, !stack.checked(i)));
    }
    out.push(("prototypes".to_string(), std::mem::take(&mut s)));
    for (i, f) in funcs.iter().enumerate() {
        out.push((format!("fn {}", f.name), e.func(i, f, &stack)));
    }
    // Spec 9.6: the run's `Limits::stack` runs out as `run::Stack` counts it. `main` runs on a
    // thread with `Limits::host_stack` of host stack, so the count, not the host, says when; a
    // machine that will not give it, or a run that outgrows it anyway, is a `HostFailure`.
    let base = tokens::text(format!("{}ULL", stack.base()));
    stmt!(s, "static void* cpl_main(void*) {{ cpl_guard_stack(); cpl_sp = {}; {}(); fflush(stdout); cpl_tflush(); return nullptr; }}", base, Name::Fn(p.main));
    stmt!(
        s,
        "int main(int argc, char** argv) {{ pthread_attr_t a; pthread_t t; pthread_attr_init(&a); cpl_args(argc, argv); for (; cpl_host_got < CPL_HOST_TRIED; cpl_host_got++) {{ pthread_attr_setstacksize(&a, (size_t)CPL_HOST_TRIES[cpl_host_got]); if (!pthread_create(&t, &a, cpl_main, nullptr)) {{ pthread_join(t, nullptr); return 0; }} }} fputs(CPL_HOST_REFUSED, stderr); return CPL_HOST_REFUSED_EXIT; }}"
    );
    out.push(("main".to_string(), s));
    out
}

impl<'a> Emit<'a> {
    /// An `Emit` with every type `funcs` and the globals use named and laid out.
    fn new(p: &'a Program, funcs: &'a [Func<CTy>], lines: &'a [u32]) -> Self {
        let mut e = Emit {
            p,
            funcs,
            recursive: recursive_regions(funcs),
            tail: Vec::new(),
            names: BTreeMap::new(),
            order: Vec::new(),
            lays: Layouts::default(),
            cells: BTreeMap::new(),
            origins: std::cell::Cell::new(&[]),
            locals: std::cell::Cell::new(&[]),
            drops: std::cell::Cell::new(&[]),
            lent: std::cell::Cell::new(&[]),
            hands: std::cell::Cell::new(None),
            lines,
        };
        for f in funcs {
            for t in &f.locals {
                e.name(t);
            }
            e.name(&f.ret);
            if let Some((_, t)) = &f.region {
                e.name(t);
            }
            e.name_built(&f.body);
        }
        for t in &p.globals {
            e.name(t);
        }
        e.order = e.by_value_order();
        let raws: Vec<CTy> = (e.names.keys())
            .filter(|t| matches!(t, CTy::Raw(_)))
            .cloned()
            .collect();
        for t in raws {
            if let CTy::Raw(elem) = &t {
                let l = e.lays.of(p, elem);
                let bytes = e.lays.cell_bytes(l);
                e.cells.insert(t, bytes);
            }
        }
        e
    }
}

impl Emit<'_> {
    fn line(&self, site: Site) -> u32 {
        match self.origins.get()[site as usize] {
            0 => 0,
            o => self.lines[o as usize - 1],
        }
    }
    /// The line of the first operation in `e` that can trap, or 0 if none can.
    fn trap_line(&self, e: &Expr<CTy>) -> u32 {
        let first = |xs: &mut dyn Iterator<Item = &Expr<CTy>>| {
            xs.map(|x| self.trap_line(x)).find(|&l| l != 0)
        };
        let inner = match &e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => first(&mut xs.iter()),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => first(&mut std::iter::once(&**x)),
            EK::Intr(_, args, _) => first(&mut args.iter().filter_map(|a| match a {
                Arg::Value(x) => Some(x),
                _ => None,
            })),
            _ => None,
        };
        match &e.kind {
            _ if inner.is_some() => inner.unwrap_or(0),
            EK::Intr(op, _, site) if ops::can_fault(*op) => self.line(*site),
            _ => 0,
        }
    }
    /// Definition order for C++: a type comes after every type it holds by value. Storage
    /// (`cpl_raw<T>`) and references need only T's declaration, which is what lets a
    /// function value reach itself through a list.
    fn by_value_order(&self) -> Vec<CTy> {
        fn visit(e: &Emit, t: &CTy, done: &mut BTreeSet<CTy>, out: &mut Vec<CTy>) {
            let t = e.p.rep(t);
            let parts: Vec<CTy> = match t {
                CTy::Struct(..) => e.p.parts(t),
                CTy::Clo(k) => e.p.captures(k),
                CTy::Fn(_, _, ms) => ms.iter().map(|k| CTy::Clo(Box::new(k.clone()))).collect(),
                // A lent value is its owner's bits.
                CTy::Lent(x) => return visit(e, x, done, out),
                _ => return,
            };
            if !done.insert(t.clone()) {
                return;
            }
            for f in &parts {
                visit(e, f, done, out);
            }
            out.push(t.clone());
        }
        let (mut done, mut out) = (BTreeSet::new(), Vec::new());
        for t in &self.order {
            visit(self, t, &mut done, &mut out);
        }
        out
    }
    /// Names the type of every value built in place, which no local may hold.
    fn name_built(&mut self, ss: &[Stmt<CTy>]) {
        fn expr(e: &mut Emit, x: &Expr<CTy>) {
            match &x.kind {
                EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                    e.name(&x.ty);
                    xs.iter().for_each(|y| expr(e, y));
                }
                EK::MakeUnion(_, y) => {
                    e.name(&x.ty);
                    expr(e, y);
                }
                // A lent value made of a place: its type may be named nowhere else.
                EK::Lent(_) => {
                    e.name(&x.ty);
                }
                EK::Inject(y) | EK::Widen(y) => expr(e, y),
                EK::Intr(_, args, _) | EK::Call(_, args, _) => args.iter().for_each(|a| {
                    if let Arg::Value(y) = a {
                        expr(e, y)
                    }
                }),
                EK::CallValue(c, xs, _) => {
                    expr(e, c);
                    xs.iter().for_each(|a| {
                        if let Arg::Value(y) = a {
                            expr(e, y)
                        }
                    });
                }
                _ => {}
            }
        }
        for st in ss {
            match st {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(_, x) | Stmt::Assign(_, x) | Stmt::Expr(x) | Stmt::Yield(x) => {
                    expr(self, x)
                }
                Stmt::Return(x) => x.iter().for_each(|x| expr(self, x)),
                // Optimized IR, which this prints, has none.
                Stmt::Fact(_) => {}
                Stmt::Check { cond, .. } => expr(self, cond),
                Stmt::If(c, a, b) => {
                    expr(self, c);
                    self.name_built(a);
                    self.name_built(b);
                }
                Stmt::Loop(a, b, _) => {
                    self.name_built(a);
                    self.name_built(b);
                }
                Stmt::Switch(c, arms) => {
                    expr(self, c);
                    arms.iter().for_each(|a| self.name_built(a));
                }
                Stmt::Region { args, body, .. } => {
                    args.iter().for_each(|a| {
                        if let Arg::Value(y) = a {
                            expr(self, y)
                        }
                    });
                    self.name_built(body);
                }
                Stmt::Event(cpl_ir::ir::EventPoint { vals: xs, .. }) => {
                    xs.iter().for_each(|x| expr(self, x))
                }
                Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
            }
        }
    }
    fn name(&mut self, t: &CTy) -> C {
        if let Some(n) = self.names.get(t) {
            return n.clone();
        }
        let rep = self.p.rep(t);
        if rep != t {
            let n = self.name(rep);
            self.names.insert(t.clone(), n.clone());
            return n;
        }
        let n: C = match t {
            CTy::Int | CTy::Range(..) | CTy::RangeTo(..) | CTy::Dom(_) | CTy::Error => {
                "int64_t".into()
            }
            CTy::Bool => "bool".into(),
            CTy::Char => "uint8_t".into(),
            CTy::U64 => "uint64_t".into(),
            CTy::I128 => "__int128".into(),
            CTy::F64 => "double".into(),
            // A constant argument only names an instance: no value has it as its type.
            CTy::Unit | CTy::Const(_) => "cpl_unit".into(),
            CTy::Raw(e) if **e == CTy::Bool => c!("cpl_raw<{}>", BOOL_CELL),
            CTy::Raw(e) => c!("cpl_raw<{}>", self.name(e)),
            CTy::Ref(e) => c!("{}*", self.name(e)),
            CTy::Lent(e) => c!("cpl_lent<{}>", self.name(e)),
            CTy::Struct(..) => {
                let n = C::from(Name::Struct(self.names.len()));
                self.names.insert(t.clone(), n.clone());
                for f in self.p.parts(t) {
                    self.name(&f);
                }
                self.order.push(t.clone());
                n
            }
            CTy::Clo(k) => {
                let n = C::from(Name::Closure(self.names.len()));
                self.names.insert(t.clone(), n.clone());
                for f in self.p.captures(k) {
                    self.name(&f);
                }
                self.order.push(t.clone());
                n
            }
            CTy::Fn(_, _, ms) => {
                let n = C::from(Name::Union(self.names.len()));
                self.names.insert(t.clone(), n.clone());
                for k in ms {
                    self.name(&CTy::Clo(Box::new(k.clone())));
                }
                self.order.push(t.clone());
                n
            }
        };
        self.names.insert(t.clone(), n.clone());
        n
    }
    fn sig(&self, i: usize, f: &Func<CTy>, leaf: bool) -> C {
        let mut ps: Vec<C> = (f.params.iter().enumerate())
            .map(|(k, (l, lent))| {
                let (t, l) = (&self.names[&f.locals[*l]], Name::Local(*l));
                if lent.lent() {
                    c!("{}& {}", t, l)
                } else if f.views.get(k).copied().unwrap_or(false) {
                    c!("{} const& {}", t, l)
                } else {
                    c!("{} {}", t, l)
                }
            })
            .collect();
        let head = if leaf { "CPL_L" } else { "static" };
        let name = Name::Fn(i);
        let Some((hands, t)) = &f.region else {
            return c!(
                "{} {} {}({})",
                head,
                &self.names[&f.ret],
                name,
                joined(&ps, ",")
            );
        };
        let t = &self.names[t];
        if self.tail[i] {
            return c!("{} {}& {}({})", head, t, name, joined(&ps, ","));
        }
        if self.recursive[i] {
            let by = if *hands == Hands::Cell { "&" } else { "" };
            ps.push(c!("cpl_body<{}{}> body", t, by));
            return c!("static int {}({})", name, joined(&ps, ","));
        }
        ps.push("B&& body".into());
        c!(
            "template <class B> static int {}({})",
            name,
            joined(&ps, ",")
        )
    }
    /// The type a generator or lender hands to the caller's code.
    fn locals_of(&self, f: usize, _lend: bool) -> CTy {
        self.funcs[f]
            .region
            .as_ref()
            .map(|(_, t)| t.clone())
            .unwrap_or(CTy::Unit)
    }
    fn place(&self, p: &Place) -> C {
        match p {
            Place::Walked(gen, ..) => match *gen {},
            Place::Local(l) => Name::Local(*l).into(),
            Place::Global(g) => Name::Global(*g).into(),
            Place::Named(c) => match *c {},
            Place::Field(b, i) => c!("{}.{}", self.place(b), format!("f{i}").as_str()),
            Place::Variant(b, i) => c!("{}.{}", self.place(b), format!("v{i}").as_str()),
            Place::Deref(b) => c!("(*{})", self.place(b)),
            Place::Through(b) => c!("{}.v", self.place(b)),
            Place::Slot(b, l) => c!(
                "{}[{}]{}",
                self.place(b),
                Name::Local(*l),
                self.cell_part(p)
            ),
        }
    }
    /// The type of the value at `p`, as the layout table gives its parts.
    fn place_ty(&self, p: &Place) -> CTy {
        match p {
            Place::Walked(gen, ..) => match *gen {},
            Place::Local(l) => self.locals.get()[*l].clone(),
            Place::Global(g) => self.p.globals[*g].clone(),
            Place::Named(c) => match *c {},
            Place::Field(b, i) | Place::Variant(b, i) => {
                let t = self.place_ty(b);
                (self.lays.get(self.p.rep(t.unlent())))
                    .and_then(|l| self.lays.part(l, *i))
                    .map_or(CTy::Error, |(_, l)| self.lays.ty[l as usize].clone())
            }
            Place::Deref(b) => match self.place_ty(b).unlent() {
                CTy::Ref(t) => (**t).clone(),
                _ => CTy::Error,
            },
            Place::Through(b) => self.place_ty(b).unlent().clone(),
            Place::Slot(b, _) => match self.place_ty(b).unlent() {
                CTy::Raw(e) => (**e).clone(),
                _ => CTy::Error,
            },
        }
    }
    /// What follows a cell of the storage at `p`'s base to name its value: a Bool cell's Bool.
    fn cell_part(&self, p: &Place) -> &'static str {
        match p {
            Place::Slot(..) if self.place_ty(p) == CTy::Bool => ".f0",
            _ => "",
        }
    }
    /// A struct's field types, in the layout table's order (not a closure's or a union's).
    fn fields(&self, t: &CTy) -> Option<Vec<CTy>> {
        let t = self.p.rep(t);
        let l = (self.lays.get(t)).filter(|_| matches!(t, CTy::Struct(..)))?;
        match &self.lays.shape[l as usize] {
            Shape::Struct(fs) => Some(
                fs.iter()
                    .map(|(_, f)| self.lays.ty[*f as usize].clone())
                    .collect(),
            ),
            _ => None,
        }
    }
    /// Intrinsic `op` on `args`, its C++ text filled in.
    fn intr(&self, e: &Expr<CTy>) -> C {
        let EK::Intr(op, args, _) = &e.kind else {
            return "/* not an intrinsic */".into();
        };
        let first = match args.first() {
            Some(Arg::Value(x)) => ops::Operand::of(&x.ty),
            _ => ops::Operand::Other,
        };
        // The storage an op makes or reaches: its result's type, else its first operand's.
        let raw = match (&e.ty, args.first()) {
            (CTy::Raw(x), _) => Some((**x).clone()),
            (_, Some(Arg::Value(x))) => match x.ty.unlent() {
                CTy::Raw(x) => Some((**x).clone()),
                _ => None,
            },
            (_, Some(Arg::View(p) | Arg::Lend(p))) => match self.place_ty(p).unlent() {
                CTy::Raw(x) => Some((**x).clone()),
                _ => None,
            },
            _ => None,
        };
        let bool_cell = raw == Some(CTy::Bool);
        let text = ops::cpp_text(*op, first);
        let a = self.intr_args(args, &text);
        let lent = matches!(e.ty, CTy::Lent(_));
        let arg = |k: &str| k.parse::<usize>().ok().and_then(|k| a.get(k)).cloned();
        tokens::fill_holes(&text, &|h| match h {
            ">" if bool_cell => ".f0".into(),
            ">" => C::default(),
            "C" if lent => c!("{}{{", &self.names[&e.ty]),
            "C" => "cpl_clone(".into(),
            "D" if lent => "}".into(),
            "D" => ")".into(),
            "*" => tokens::joined(&a, ","),
            "W" if let Some(cell) = self.cells.get(&e.ty) => {
                format!("INT64_C({cell})").as_str().into()
            }
            "T" if let Some(t) = self.names.get(self.p.rep(&e.ty)) => t.into(),
            h if let (Some(k), true) = (h.strip_prefix('<'), bool_cell) => match arg(k) {
                Some(x) => c!("{}{{{}}}", BOOL_CELL, x),
                None => format!("${h}").as_str().into(),
            },
            h => arg(h.trim_start_matches('<')).unwrap_or_else(|| format!("${h}").as_str().into()),
        })
    }
    fn expr(&self, e: &Expr<CTy>) -> C {
        let list = |xs: &[Expr<CTy>]| {
            let mut out = C::default();
            for (k, x) in xs.iter().enumerate() {
                if k > 0 {
                    out.push(",");
                }
                out.push(self.expr(x));
            }
            out
        };
        // Only a value of a named type is built by name.
        let ty = || &self.names[&e.ty];
        match &e.kind {
            EK::WalkBuild { gen, .. } => match *gen {},
            EK::Int(i) if *i == i64::MIN => "INT64_MIN".into(),
            EK::Int(i) => format!("INT64_C({i})").as_str().into(),
            // The shortest decimal that reads back as these bits.
            EK::F64(b) => format!("{:?}", f64::from_bits(*b)).as_str().into(),
            EK::Bool(b) => b.to_string().as_str().into(),
            EK::Text(t) => {
                let lit: String = t
                    .bytes()
                    .map(|b| format!("\\x{b:02x}"))
                    .collect::<Vec<_>>()
                    .join("\"\"");
                let lit = format!("\"{lit}\", {}", t.len());
                c!("{}::of({})", ty(), lit.as_str())
            }
            EK::Unit => "cpl_unit{}".into(),
            EK::DomLen(_) | EK::DomLo(_) | EK::DomHeld(_) | EK::DomCounted(_) => {
                "/* unresolved domain value */".into()
            }
            EK::HasBound(..) => "/* undecided bound test */".into(),
            EK::TypeValue(_) => "/* ungiven value parameter */".into(),
            // A copy of a value holding storage is a new value: its own storage, cell by cell.
            EK::Copy(_) | EK::Move(_) if e.ty == CTy::Unit => "cpl_unit{}".into(),
            EK::Copy(p) if self.stores(&e.ty) => c!("cpl_clone({})", self.place(p)),
            EK::Copy(p) => self.place(p),
            // A move leaves its place empty, so a release of the place later releases nothing.
            EK::Move(p) if self.stores(&e.ty) => c!("std::exchange({}, {{}})", self.place(p)),
            EK::Move(p) => self.place(p),
            EK::Lent(p) => c!("{}{{{}}}", ty(), self.place(p)),
            EK::AddrOf(p) => c!("(&{})", self.place(p)),
            EK::Tag(p) => c!("{}.tag", self.place(p)),
            EK::MakeStruct(xs) if self.fields(&e.ty).is_some() => {
                // A lent slot holds the value's bits, read where it is: nothing in it is copied.
                let fs = self.fields(&e.ty).unwrap_or_default();
                let mut parts = C::default();
                for (k, (x, f)) in xs.iter().zip(&fs).enumerate() {
                    if k > 0 {
                        parts.push(",");
                    }
                    parts.push(match f {
                        CTy::Lent(_) => c!("{}{{{}}}", &self.names[f], self.borrowed(x)),
                        _ => self.expr(x),
                    });
                }
                c!("{}{{{}}}", ty(), parts)
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => c!("{}{{{}}}", ty(), list(xs)),
            EK::MakeUnion(i, x) => c!("{}::{}({})", ty(), format!("m{i}").as_str(), self.expr(x)),
            EK::Inject(x) | EK::Widen(x) => self.expr(x),
            EK::Call(Target::Inst(f), args, site) if let Some(op) = self.funcs[*f].fast => self
                .expr(&Expr {
                    kind: EK::Intr(op, args.clone(), *site),
                    ty: e.ty.clone(),
                    site: e.site,
                }),
            EK::Call(Target::Inst(f), args, _) => {
                c!("{}({})", Name::Fn(*f), self.call_args(*f, args))
            }
            EK::Call(..) | EK::CallValue(..) | EK::Pass(..) => "/* not canonical */".into(),
            EK::Intr(..) => self.intr(e),
        }
    }
    fn leave(&self, what: Leave, ctx: Ctx) -> C {
        match (what, ctx.inner) {
            (Leave::Break, Inner::Loop(_)) => "break;".into(),
            (Leave::Break, Inner::Region(_)) => "return 1;".into(),
            (Leave::Continue, Inner::Loop(l)) => tokens::text(format!("goto next{l};")),
            (Leave::Continue, Inner::Region(false)) => "return 0;".into(),
            (Leave::Continue, Inner::Region(true)) => "return 3;".into(),
            // A `return` that was carried out of a region body.
            (Leave::Return, _) if ctx.in_lambda => "return 2;".into(),
            (Leave::Return, _) if ctx.fn_region => "return cpl_code;".into(),
            (Leave::Return, _) => "return cpl_ret;".into(),
            (Leave::Break | Leave::Continue, Inner::None) => "/* nothing to leave */;".into(),
        }
    }
    /// The line `cpl_at` is set to around `st`, where the interpreter sets `Machine::at`: at an
    /// operation that can trap, and around a call, which may run other lines of the user's file.
    fn around(&self, st: &Stmt<CTy>) -> Option<u32> {
        match st {
            Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) => match &e.kind {
                EK::Call(_, _, site) => Some(self.line(*site)),
                _ => None,
            },
            Stmt::Region { site, .. } => Some(self.line(*site)),
            Stmt::Yield(_) | Stmt::LendOut(_) => Some(0),
            _ => None,
        }
    }

    fn block(&self, b: &[Stmt<CTy>], s: &mut C, label: &mut usize, ctx: Ctx) {
        for st in b {
            let around = self.around(st);
            let read = match st {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Yield(e) => Some(e),
                Stmt::If(e, ..) | Stmt::Switch(e, _) | Stmt::Return(Some(e)) => Some(e),
                _ => None,
            };
            // A call in a `return` runs other lines like any call; the caller's own `around`
            // restores `cpl_at` once it returns.
            let mut line = read.map_or(0, |e| self.trap_line(e));
            if let (0, Stmt::Return(Some(e))) = (line, st) {
                if let EK::Call(_, _, site) = &e.kind {
                    line = self.line(*site);
                }
            }
            if line != 0 && around.is_none() {
                stmt!(s, "cpl_at = {};", tokens::text(line));
            }
            match around {
                Some(0) => stmt!(s, "{{ int cpl_was = cpl_at;"),
                Some(line) => stmt!(s, "{{ const int cpl_was = cpl_at = {};", tokens::text(line)),
                None => {}
            }
            match st {
                Stmt::Walk { gen, .. } => match *gen {},
                Stmt::Let(_, e) | Stmt::Assign(Place::Local(_), e) if e.ty == CTy::Unit => {
                    s.push(self.effect(e))
                }
                Stmt::Let(l, e) => stmt!(s, "{} = {};", Name::Local(*l), self.bound(*l, e)),
                Stmt::Assign(p, e) => stmt!(s, "{} = {};", self.place(p), self.assigned(p, e)),
                Stmt::Expr(e) => stmt!(s, "(void)({});", self.expr(e)),
                Stmt::Fact(_) => {}
                Stmt::If(c, a, b2) => {
                    stmt!(s, "if ({}) {{", self.expr(c));
                    self.block(a, s, label, ctx);
                    if !b2.is_empty() {
                        stmt!(s, "}} else {{");
                        self.block(b2, s, label, ctx);
                    }
                    stmt!(s, "}}");
                }
                Stmt::Loop(body, step, _) => {
                    *label += 1;
                    let me = *label;
                    stmt!(s, "for (;;) {{");
                    let inner = Inner::Loop(me);
                    self.block(body, s, label, Ctx { inner, ..ctx });
                    stmt!(s, "{}:;", tokens::text(format!("next{me}")));
                    let inner = Inner::None;
                    self.block(step, s, label, Ctx { inner, ..ctx });
                    stmt!(s, "}}");
                }
                // Printed as a chain of tests, so a `break` inside an arm still leaves the loop around it.
                Stmt::Switch(c, arms) => {
                    for (i, a) in arms.iter().enumerate() {
                        let head = if i == 0 { "if" } else { "} else if" };
                        stmt!(s, "{} ({} == {}) {{", head, self.expr(c), tokens::text(i));
                        self.block(a, s, label, ctx);
                    }
                    if !arms.is_empty() {
                        stmt!(s, "}}");
                    }
                }
                Stmt::Break => stmt!(s, "{}", self.leave(Leave::Break, ctx)),
                Stmt::Continue => stmt!(s, "{}", self.leave(Leave::Continue, ctx)),
                Stmt::Return(e) => {
                    if ctx.in_lambda || ctx.fn_region {
                        if let (Some(e), false) = (e, ctx.fn_region) {
                            stmt!(s, "cpl_ret = {};", self.expr(e));
                        }
                        stmt!(s, "{}", self.leave(Leave::Return, ctx));
                    } else {
                        match e {
                            Some(e) => stmt!(s, "return {};", self.expr(e)),
                            None => stmt!(s, "return cpl_unit{{}};"),
                        }
                    }
                }
                // The caller's code is a C++ lambda the callee calls. Its result says how it left:
                // 0 went on, 1 `break`, 2 `return`, 3 `continue` of a loop around a lend.
                Stmt::Region { target: Target::Inst(f), body, .. }
                    if self.tail[*f] && !regions::leaves(body, false) =>
                {
                    self.cell_region(st, s, label, ctx)
                }
                Stmt::Region {
                    target,
                    args,
                    var,
                    lend,
                    body,
                    ..
                } => {
                    let Target::Inst(f) = target else { continue };
                    let a: Vec<C> = args.iter().map(|a| self.arg(a)).collect();
                    let vt = &self.names[&self.locals_of(*f, *lend)];
                    let mut lam = C::default();
                    let (inner, fn_region) = (Inner::Region(*lend), ctx.fn_region);
                    let in_lambda = true;
                    self.block(body, &mut lam, label, Ctx { inner, in_lambda, fn_region });
                    let by = if *lend { "&" } else { "" };
                    stmt!(s, "{{");
                    stmt!(s, "auto code = [&]({}{} {}) -> int {{", vt, by, Name::Local(*var));
                    s.push(self.item_release(*var, *lend));
                    s.push(lam);
                    stmt!(s, "return 0;");
                    stmt!(s, "}};");
                    stmt!(s, "int c = {};", self.region_call(*f, a));
                    stmt!(s, "cpl_at = cpl_was;");
                    stmt!(s, "if (c == 2) {}", self.leave(Leave::Return, ctx));
                    if *lend && !matches!(ctx.inner, Inner::None) {
                        stmt!(s, "if (c == 1) {}", self.leave(Leave::Break, ctx));
                        stmt!(s, "if (c == 3) {}", self.leave(Leave::Continue, ctx));
                    }
                    stmt!(s, "}}");
                }
                // A generator stops as soon as the caller's code leaves.
                Stmt::Yield(e) if ctx.in_lambda => stmt!(
                    s,
                    "{{ int c = body({}); cpl_at = cpl_was; if (c) {{ cpl_code = c; return 2; }} }}",
                    self.item(e)
                ),
                Stmt::Yield(e) => stmt!(
                    s,
                    "{{ int c = body({}); cpl_at = cpl_was; if (c) return c; }}",
                    self.item(e)
                ),
                // Events go to the trace stream in order (`cpl_tput`).
                Stmt::Event(ev) => {
                    // The code that shows an event's value places no events of its own. The
                    // values are shown before the event is written, so one that traps leaves
                    // no event, as on the engine.
                    let label = format!("ev {}", ev.label(self.funcs));
                    stmt!(s, "if (!cpl_capture) {{ std::string cpl_e; cpl_capture = &cpl_e;");
                    for v in &ev.vals {
                        stmt!(s, "cpl_e += ' '; {};", self.expr(v));
                    }
                    let (text, len) = (tokens::text(format!("{label:?}")), tokens::text(label.len()));
                    stmt!(s, "cpl_capture = nullptr; cpl_tput({}, {}); cpl_tput(cpl_e.data(), cpl_e.size()); cpl_tput(\"\\n\", 1); }}", text, len);
                }
                // A lender finishes its own code first; the caller leaves after it.
                Stmt::LendOut(p) => stmt!(s, "cpl_code = body({});", self.place(p)),
                // Ownership's release runs here; a local in `Func::drops` is released when the
                // fn leaves (`cpl_exit`), and a value moved out of it was left empty.
                Stmt::Drop(p) => stmt!(s, "cpl_drop({});", self.place(p)),
                Stmt::Check {
                    kind,
                    cond,
                    msg,
                    site,
                } => {
                    let at = match self.line(*site) {
                        0 => C::default(),
                        n => c!("cpl_at = {};", tokens::text(n)),
                    };
                    let code = tokens::text(format!("{:?}", kind.code().0));
                    let msg = tokens::text(format!("{msg:?}"));
                    stmt!(s, "if (!{}) {{ {}cpl_trap({}, {}); }}", self.expr(cond), at, code, msg)
                }
            }
            if around.is_some() {
                stmt!(s, "cpl_at = cpl_was; }}");
            }
        }
    }
}

/// A generator or lender that can call itself cannot take the caller's code as a template
/// parameter: each level would be a new type. Those take it as two words.
fn recursive_regions(funcs: &[Func<CTy>]) -> Vec<bool> {
    fn edges(b: &[Stmt<CTy>], out: &mut Vec<usize>) {
        fn ex(e: &Expr<CTy>, out: &mut Vec<usize>) {
            if let EK::Call(Target::Inst(j), _, _) = &e.kind {
                out.push(*j);
            }
        }
        for s in b {
            match s {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) => ex(e, out),
                Stmt::If(_, a, b2) | Stmt::Loop(a, b2, _) => {
                    edges(a, out);
                    edges(b2, out);
                }
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| edges(a, out)),
                Stmt::Region { target, body, .. } => {
                    if let Target::Inst(j) = target {
                        out.push(*j);
                    }
                    edges(body, out);
                }
                _ => {}
            }
        }
    }
    let graph: Vec<Vec<usize>> = funcs
        .iter()
        .map(|f| {
            let mut out = Vec::new();
            edges(&f.body, &mut out);
            out
        })
        .collect();
    (0..funcs.len())
        .map(|i| {
            if funcs[i].region.is_none() {
                return false;
            }
            let mut seen = vec![false; funcs.len()];
            let mut stack = graph[i].clone();
            while let Some(j) = stack.pop() {
                if j == i {
                    return true;
                }
                if !std::mem::replace(&mut seen[j], true) {
                    stack.extend(graph[j].iter().copied());
                }
            }
            false
        })
        .collect()
}

/// The runtime's host glue: what a run needs of its host and the engine has no meaning for (the
/// trace buffer, the trap's exit, the stack's guard and count, a generator's thunk). None of
/// these computes a value; every other helper is an `ops` row's or on its way to one.
pub const GLUE: &[&str] = &[
    "cpl_at",
    "cpl_capture",
    "cpl_tb",
    "cpl_tn",
    "cpl_tput",
    "cpl_tflush",
    "CPL_NORETURN",
    "cpl_trap",
    "cpl_fail",
    "cpl_segv",
    "cpl_altstack",
    "__asan_default_options",
    "cpl_guard_stack",
    "cpl_host_got",
    "cpl_sp",
    "cpl_frame",
    "cpl_fill",
    "cpl_args",
    "cpl_body",
];

/// The runtime's GLUE, which `next_cpp_glue_lines` counts apart from its value runtime.
mod func;
mod glue;
mod regions;
mod runtime;
use runtime::runtime;
#[cfg(test)]
use runtime::GLUE_TEXT;
#[cfg(test)]
use runtime::{no_parts, with_parts};
mod tokens;
pub use tokens::Style;
use tokens::{c, joined, Name, C};
mod values;

// The case runner's g++ wrapper: a test that builds the C++ it emits does IO (arch.purity).
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
#[path = "../../cpl-cases/src/run/cxx.rs"]
mod cxx;

// The wrapper writes its files through the runner's atomic writer (signals.artifact).
#[cfg(test)]
#[allow(clippy::disallowed_methods, dead_code)]
#[path = "../../cpl-cases/src/artifact.rs"]
mod artifact;

/// The C++ runtime's helpers against `ops`, row by row, on the edges of each operand's range.
#[cfg(test)]
mod tests;
