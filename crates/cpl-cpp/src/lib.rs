//! Contract 7: the C++ emitter. A printer over canonical IR: one C++ shape per
//! node kind, and no decision of its own.
use cpl_ir::ir::*;
use cpl_ir::layout::{Layouts, Shape};
use cpl_ir::ops;
use cpl_ir::prog::{CTy, Program};
use cpl_ir::run::Limits;
use std::collections::{BTreeMap, BTreeSet};

/// One statement's tokens, its line ended (`tokens::Tok::Nl`).
macro_rules! stmt {
    ($s:expr, $($t:tt)*) => {{
        $s.push($crate::tokens::c!($($t)*));
        $s.0.push($crate::tokens::Tok::Nl);
    }};
}

/// The C++ type of a cell of Bool storage, and the part of it that is the Bool.
const BOOL_CELL: &str = "cpl_bool_cell";

/// Only a single statement that cannot absorb an else or declare a local
/// can stand alone as a branch. Other output keeps its block scope.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BranchForm {
    Standalone,
    Braced,
}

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
    /// A step that needs statements has a label. Otherwise C++ steps on continue.
    Loop(Option<usize>),
    Region(bool),
}

struct Emit<'a> {
    p: &'a Program,
    funcs: &'a [Func<CTy>],
    /// The order of function definitions and which generators can reach themselves.
    calls: cpl_ir::run::CallOrder,
    /// Lenders that return the cell they lend (`tail_lenders`).
    tail: Vec<bool>,
    names: BTreeMap<CTy, C>,
    order: Vec<CTy>,
    /// The IR's layout table: field order, members and where the tag is.
    lays: Layouts,
    /// Tagged values whose alternatives all use the same C++ payload.
    uniform: BTreeSet<CTy>,
    /// The bytes a cell of each storage type takes (`Layouts::cell_bytes`).
    cells: BTreeMap<CTy, i64>,
    write_only: BTreeSet<CTy>,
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
impl<'a> Emit<'a> {
    /// An `Emit` with every type the reachable functions and globals use named and laid out.
    fn new(p: &'a Program, funcs: &'a [Func<CTy>], lines: &'a [u32]) -> Self {
        let mut e = Emit {
            p,
            funcs,
            calls: cpl_ir::run::CallOrder::new(p, funcs),
            tail: Vec::new(),
            names: BTreeMap::new(),
            order: Vec::new(),
            lays: Layouts::default(),
            uniform: BTreeSet::new(),
            cells: BTreeMap::new(),
            write_only: BTreeSet::new(),
            origins: std::cell::Cell::new(&[]),
            locals: std::cell::Cell::new(&[]),
            drops: std::cell::Cell::new(&[]),
            lent: std::cell::Cell::new(&[]),
            hands: std::cell::Cell::new(None),
            lines,
        };
        for i in 0..e.calls.postorder.len() {
            let f = &funcs[e.calls.postorder[i]];
            for t in &f.locals {
                e.name(t);
            }
            e.name(&f.ret);
            if let Some((_, t)) = &f.region {
                e.name(t);
            }
            // An aggregate built in place may have no local of its type.
            visit_exprs(&f.body, &mut |x| {
                if matches!(
                    x.kind,
                    EK::MakeStruct(_) | EK::MakeClosure(_) | EK::MakeUnion(..) | EK::Lent(_)
                ) {
                    e.name(&x.ty);
                }
            });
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
            CTy::Packed(cell) => {
                use cpl_ir::prog::IntCell::*;
                match cell {
                    U8 => "uint8_t",
                    I8 => "int8_t",
                    U16 => "uint16_t",
                    I16 => "int16_t",
                    U32 => "uint32_t",
                    I32 => "int32_t",
                }
                .into()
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
    fn sig(&self, i: usize, f: &Func<CTy>) -> C {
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

        let name = Name::Fn(i);
        let Some((hands, t)) = &f.region else {
            return c!("{} {}({})", &self.names[&f.ret], name, joined(&ps, ","));
        };
        let t = &self.names[t];
        if self.tail[i] {
            return c!(
                "{}& {}({})",
                &self.names[&self.region_type(i)],
                name,
                joined(&ps, ",")
            );
        }
        // Recursing with a templated callback would instantiate a new type at each level.
        if self.calls.recursive[i] {
            let by = if matches!(hands, Hands::Cell | Hands::Steered) {
                "&"
            } else {
                ""
            };
            ps.push(c!("cpl_body<{}{}> cpl_callback", t, by));
            return c!("int {}({})", name, joined(&ps, ","));
        }
        ps.push("B&& cpl_callback".into());
        c!("template <class B> int {}({})", name, joined(&ps, ","))
    }
    /// The type a generator or lender hands to the caller's code.
    fn region_type(&self, f: usize) -> CTy {
        if self.tail[f] {
            let func = &self.funcs[f];
            if let Some(Stmt::LendOut(slot @ Place::Slot(..))) = func.body.last() {
                let ty = self.place_ty_in(slot, &func.locals);
                if matches!(ty, CTy::Packed(_)) {
                    return ty;
                }
            }
        }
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
            Place::Field(b, i) => c!("{}.{}", self.place(b), Name::Field(*i)),
            Place::Variant(b, i) => self.variant(b, *i),
            Place::Deref(b) => c!("(*{})", self.place(b)),
            Place::Through(b) => c!("{}.v", self.place(b)),
            Place::Slot(b, _)
                if self
                    .write_only
                    .contains(self.p.rep(self.place_ty(b).unlent())) =>
            {
                c!("{}[0]", self.place(b))
            }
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
        self.place_ty_in(p, self.locals.get())
    }
    fn place_ty_in(&self, p: &Place, locals: &[CTy]) -> CTy {
        match p {
            Place::Walked(gen, ..) => match *gen {},
            Place::Local(l) => locals[*l].clone(),
            Place::Global(g) => self.p.globals[*g].clone(),
            Place::Named(c) => match *c {},
            Place::Field(b, i) | Place::Variant(b, i) => {
                let t = self.place_ty_in(b, locals);
                (self.lays.get(self.p.rep(t.unlent())))
                    .and_then(|l| self.lays.part(l, *i))
                    .map_or(CTy::Error, |(_, l)| self.lays.ty[l as usize].clone())
            }
            Place::Deref(b) => match self.place_ty_in(b, locals).unlent() {
                CTy::Ref(t) => (**t).clone(),
                _ => CTy::Error,
            },
            Place::Through(b) => self.place_ty_in(b, locals).unlent().clone(),
            Place::Slot(b, _) => match self.place_ty_in(b, locals).unlent() {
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
        let text = ops::cpp_text(*op, first, self.write_only.contains(self.p.rep(&e.ty)));
        let lent = matches!(e.ty, CTy::Lent(_));
        let arg = |k: &str| {
            k.parse::<usize>()
                .ok()
                .and_then(|k| args.get(k))
                .map(|a| self.arg(a))
        };
        let expr = tokens::fill_holes(&text, &|h| match h {
            "R" if let Some(Arg::Value(x)) = args.first() => self.borrowed(x),
            "R" if let Some(a) = args.first() => self.arg(a),
            ">" if bool_cell => ".f0".into(),
            ">" => C::default(),
            "C" if lent => c!("{}{{", &self.names[&e.ty]),
            "C" => "cpl_clone(".into(),
            "D" if lent => "}".into(),
            "D" => ")".into(),
            "*" => tokens::joined(&args.iter().map(|a| self.arg(a)).collect::<Vec<_>>(), ","),
            "W" if let Some(cell) = self.cells.get(&e.ty) => Name::Int(*cell).into(),
            "T" if let Some(t) = self.names.get(self.p.rep(&e.ty)) => t.into(),
            h if let (Some(k), true) = (h.strip_prefix('<'), bool_cell) => match arg(k) {
                Some(x) => c!("{}{{{}}}", BOOL_CELL, x),
                None => format!("${h}").as_str().into(),
            },
            h => arg(h.trim_start_matches('<')).unwrap_or_else(|| format!("${h}").as_str().into()),
        });
        // C++ promotes a pair of uint32_t operands to unsigned arithmetic.
        // Restore Int at the read, before the result can be used inline.
        if matches!(raw, Some(CTy::Packed(_))) && e.ty == CTy::Int {
            c!("int64_t({})", expr)
        } else {
            expr
        }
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
            EK::Kept(gen, ..) => match *gen {},
            EK::Int(i) => Name::Int(*i).into(),
            // The shortest decimal that reads back as these bits.
            EK::F64(b) => format!("{:?}", f64::from_bits(*b)).as_str().into(),
            EK::Bool(b) => b.to_string().as_str().into(),
            EK::Text(t) => c!(
                "cpl_text({}, {})",
                tokens::literal(t),
                tokens::text(t.len())
            ),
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
            EK::Move(p) if self.stores(&e.ty) => c!("cpl_take({})", self.place(p)),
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
            EK::MakeUnion(i, x) if self.uniform.contains(self.p.rep(&e.ty)) => {
                c!("{}{{{}, {}}}", ty(), tokens::text(i), self.expr(x))
            }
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
            (Leave::Continue, Inner::Loop(None)) => "continue;".into(),
            (Leave::Continue, Inner::Loop(Some(l))) => tokens::text(format!("goto next{l};")),
            (Leave::Continue, Inner::Region(false)) => "return 0;".into(),
            (Leave::Continue, Inner::Region(true)) => "return 3;".into(),
            // A `return` that was carried out of a region body.
            (Leave::Return, _) if ctx.in_lambda => "return 2;".into(),
            (Leave::Return, _) if ctx.fn_region => "return cpl_code;".into(),
            (Leave::Return, _) => "return cpl_ret;".into(),
            (Leave::Break | Leave::Continue, Inner::None) => "/* nothing to leave */;".into(),
        }
    }
    /// A function or loop body that can set a user line restores its caller's line on
    /// every exit. Like the interpreter's `enter`, a call leaves its own site active
    /// after it returns. Library bodies without origins inherit that line across calls.
    fn save_line(&self, s: &mut C) {
        if self.origins.get().iter().any(|&o| o != 0) {
            stmt!(
                s,
                "cpl_exit cpl_restore{{[was = cpl_at] {{ cpl_at = was; }}}};"
            );
        }
    }

    fn block(&self, b: &[Stmt<CTy>], s: &mut C, locals: &mut func::Locals, ctx: Ctx) -> BranchForm {
        let base = locals.pending.len();
        let mut shape = BranchForm::Braced;
        let mut active = 0;
        for st in b {
            let line = self.statement_line(st);
            if line != 0 && line != active {
                stmt!(s, "cpl_at = {};", tokens::text(line));
                active = line;
            }
            // Calls restore the caller's line. A nested block can leave a
            // different line active on each path back to this one.
            if matches!(
                st,
                Stmt::If(..) | Stmt::Loop(..) | Stmt::Switch(..) | Stmt::Region { .. }
            ) {
                active = 0;
            }
            // An assignment alone in its block has no later use to scope.
            if let (Stmt::Assign(Place::Local(l), e), true) = (st, b.len() > 1) {
                if e.ty != CTy::Unit {
                    locals.bind(*l, self.bound(*l, e).delimited(), s);
                    continue;
                }
            }
            let emitted = self.statement(st, s, locals, ctx);
            if b.len() == 1 && line == 0 {
                shape = emitted;
            }
        }
        locals.end_block(base, s.0.len());
        shape
    }
    fn statement_line(&self, st: &Stmt<CTy>) -> u32 {
        match st {
            Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Return(Some(e)) => {
                match &e.kind {
                    EK::Call(_, _, site) => self.line(*site),
                    _ => self.trap_line(e),
                }
            }
            Stmt::Yield(e) | Stmt::If(e, ..) | Stmt::Switch(e, _) => self.trap_line(e),
            Stmt::Region { site, .. } => self.line(*site),
            _ => 0,
        }
    }

    fn arm(&self, arm: &[Stmt<CTy>], s: &mut C, locals: &mut func::Locals, ctx: Ctx) {
        let start = s.0.len();
        stmt!(s, "{{");
        let body = s.0.len();
        if self.block(arm, s, locals, ctx) == BranchForm::Standalone {
            // A standalone statement has no binding or region offsets to relocate.
            s.0.drain(start..body);
        } else {
            stmt!(s, "}}");
        }
    }

    fn branch(
        &self,
        test: &Expr<CTy>,
        yes: &[Stmt<CTy>],
        no: &[Stmt<CTy>],
        s: &mut C,
        locals: &mut func::Locals,
        ctx: Ctx,
    ) {
        if let Some((local, rhs)) = self.selection(test, yes, no) {
            locals.bind(local, rhs, s);
        } else if yes.is_empty() && !no.is_empty() {
            stmt!(s, "if (!({}))", self.expr(test).delimited());
            self.arm(no, s, locals, ctx);
        } else {
            stmt!(s, "if ({})", self.expr(test).delimited());
            self.arm(yes, s, locals, ctx);
            if !no.is_empty() {
                stmt!(s, "else");
                self.arm(no, s, locals, ctx);
            }
        }
    }

    fn statement(
        &self,
        st: &Stmt<CTy>,
        s: &mut C,
        locals: &mut func::Locals,
        ctx: Ctx,
    ) -> BranchForm {
        // Mark a statement standalone only where its complete spelling is known.
        macro_rules! standalone {
            ($($t:tt)*) => {{
                stmt!(s, $($t)*);
                return BranchForm::Standalone;
            }};
        }
        match st {
            Stmt::Walk { gen, .. } => match *gen {},
            Stmt::Let(_, e) | Stmt::Assign(Place::Local(_), e) if e.ty == CTy::Unit => {
                s.push(self.effect(e))
            }
            Stmt::Let(l, e) => locals.bind(*l, self.bound(*l, e).delimited(), s),
            Stmt::Assign(p, e) => {
                standalone!("{} = {};", self.place(p), self.assigned(p, e).delimited())
            }
            Stmt::Expr(e) => standalone!("(void)({});", self.expr(e)),
            Stmt::Fact(_) => {}
            Stmt::If(test, yes, no) => self.branch(test, yes, no, s, locals, ctx),
            Stmt::Loop(body, step, _) => self.loop_body(body, step, s, locals, ctx),
            // Printed as a chain of tests, so a `break` inside an arm still leaves the loop around it.
            Stmt::Switch(c, arms) => {
                for (i, a) in arms.iter().enumerate() {
                    let head = if i == 0 { "if" } else { "else if" };
                    stmt!(s, "{} ({} == {})", head, self.expr(c), tokens::text(i));
                    self.arm(a, s, locals, ctx);
                }
            }
            Stmt::Break => standalone!("{}", self.leave(Leave::Break, ctx)),
            Stmt::Continue => standalone!("{}", self.leave(Leave::Continue, ctx)),
            Stmt::Return(e) if ctx.in_lambda || ctx.fn_region => {
                if let (Some(e), false) = (e, ctx.fn_region) {
                    stmt!(s, "cpl_ret = {};", self.expr(e));
                }
                stmt!(s, "{}", self.leave(Leave::Return, ctx));
            }
            Stmt::Return(Some(e)) => standalone!("return {};", self.expr(e).delimited()),
            Stmt::Return(None) => standalone!("return {{}};"),
            Stmt::Region { .. } => self.region(st, s, locals, ctx),
            // A generator stops as soon as the caller's code leaves.
            Stmt::Yield(e) if ctx.in_lambda => stmt!(
                s,
                "if (int c = cpl_callback({})) {{ cpl_code = c; return 2; }}",
                self.item(e)
            ),
            Stmt::Yield(e) => {
                stmt!(s, "if (int c = cpl_callback({})) return c;", self.item(e))
            }
            // Events go to the trace stream in order (`cpl_tput`).
            Stmt::Event(ev) => self.event(ev, s),
            // A lender finishes its own code first; the caller leaves after it.
            Stmt::LendOut(p) => s.push(self.lend_out(p, ctx)),
            // Ownership's release runs here; a local in `Func::drops` is released when the
            // fn leaves (`cpl_exit`), and a value moved out of it was left empty.
            Stmt::Drop(p) => standalone!("cpl_drop({});", self.place(p)),
            Stmt::Check {
                kind,
                cond,
                msg,
                site,
            } => self.check(kind.code().0, cond, msg, *site, s),
        }
        BranchForm::Braced
    }

    fn check(&self, code: &str, cond: &Expr<CTy>, msg: &str, site: Site, s: &mut C) {
        let at = match self.line(site) {
            0 => C::default(),
            n => c!("cpl_at = {};", tokens::text(n)),
        };
        let code = tokens::text(format!("{:?}", code));
        let msg = tokens::text(format!("{msg:?}"));
        stmt!(
            s,
            "if (!{}) {{ {}cpl_trap({}, {}); }}",
            self.expr(cond),
            at,
            code,
            msg
        )
    }

    fn event(&self, ev: &EventPoint<CTy>, s: &mut C) {
        // The code that shows an event's value places no events of its own. The
        // values are shown before the event is written, so one that traps leaves
        // no event, as on the engine.
        let label = format!("ev {}", ev.label(self.funcs));
        stmt!(
            s,
            "if (!cpl_capture) {{ std::string cpl_e; cpl_capture = &cpl_e;"
        );
        for v in &ev.vals {
            stmt!(s, "cpl_e += ' '; {};", self.expr(v));
        }
        let (text, len) = (
            tokens::text(format!("{label:?}")),
            tokens::text(label.len()),
        );
        stmt!(s, "cpl_capture = nullptr; cpl_tput({}, {}); cpl_tput(cpl_e.data(), cpl_e.size()); cpl_tput(\"\\n\", 1); }}", text, len);
    }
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
    "cpl_segv",
    "cpl_altstack",
    "__asan_default_options",
    "cpl_guard_stack",
    "cpl_overflow_line",
    "cpl_sp",
    "cpl_frame",
    "cpl_fill",
    "cpl_args",
    "cpl_body",
];

/// The runtime's GLUE, which `next_cpp_glue_lines` counts apart from its value runtime.
mod assemble;
pub use assemble::{emit, headed, parts, parts_with_stack, Output, Release};
mod func;
mod glue;
mod regions;
mod runtime;
#[cfg(test)]
use runtime::{glue_text, no_parts, runtime, with_parts};
mod tokens;
pub use tokens::Style;
use tokens::{c, joined, Name, Tok, C};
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
