//! Types as an agent reads them in a query key or a log field (signals.md 1a): the language's
//! own syntax, items by path. Unlike a diagnostic's `show_ty`, it needs no inference state.
use crate::ty::{
    BodyOf, CloRef, ConstArg, DomId, End, FnId, ImplId, LambdaId, StructId, TopValueId, TraitId, Ty,
};
use cpl_base::ids::SourceId;
use cpl_base::log::Val;
use cpl_base::show::{item_path, Names, Show, Shown};

/// `t` in the language's syntax, structs and fns by path.
pub fn ty_text(t: &Ty, names: &dyn Names) -> String {
    ty_text_with(t, names, &ByPlace(names))
}

/// How a type names what only its program's source says: a body's domain and a constant
/// argument. A key or a log names them by place ([`ByPlace`]); a hover by what the user wrote.
pub trait Written {
    fn domain(&self, d: &DomId) -> String;
    fn constant(&self, at: &SourceId) -> String;
    /// Struct `d` at `ts` as the program writes it (`?T`, `[D]T`, `(A, B)`, a bare name), or
    /// `None` for its path.
    fn structure(&self, _d: StructId, _ts: &[Ty], _show: &dyn Fn(&Ty) -> String) -> Option<String> {
        None
    }
    /// Type parameter `i` of the declaration a type is read in: `V` where its name is known.
    fn param(&self, i: usize) -> String {
        format!("T{i}")
    }
}

/// Each by its place: `program.f@0.0#1`, `const@program.P span=3..4`.
pub struct ByPlace<'a>(pub &'a dyn Names);

impl Written for ByPlace<'_> {
    fn domain(&self, d: &DomId) -> String {
        d.to_string()
    }
    fn constant(&self, at: &SourceId) -> String {
        format!("const@{}", Shown::of(at, self.0).text())
    }
}

/// `t` as [`ty_text`] writes it, domains and constants as `written` names them.
pub fn ty_text_with(t: &Ty, names: &dyn Names, written: &dyn Written) -> String {
    let show = |t: &Ty| ty_text_with(t, names, written);
    let list = |ts: &[Ty]| ts.iter().map(show).collect::<Vec<_>>().join(", ");
    match t {
        Ty::Int => "Int".into(),
        Ty::Bool => "Bool".into(),
        Ty::Char => "Char".into(),
        Ty::U64 => "U64".into(),
        Ty::I128 => "I128".into(),
        Ty::F64 => "F64".into(),
        Ty::Unit => "()".into(),
        Ty::Range(lo, i64::MAX) => format!("{lo}.."),
        Ty::Range(lo, hi) => format!("{lo}..={hi}"),
        Ty::RangeOf(_) => "range".into(),
        Ty::AnyRange(_) => "_..=_".into(),
        Ty::RangeEnds { lo, hi, inclusive } => {
            let end = |e: &End| match e {
                End::Lit(k) => k.to_string(),
                End::Of(t) => show(t),
                End::Global { id, .. } => item_path(id.0, names),
            };
            let dots = if *inclusive { "..=" } else { ".." };
            format!("{}{dots}{}", end(lo), end(hi))
        }
        Ty::RangeTo(d, m, lo, k) => {
            format!("{lo}..={}.{}{k:+}", show(d), item_path(m.0, names))
        }
        Ty::Const(ConstArg::Int(k)) => k.to_string(),
        Ty::Const(ConstArg::At(at)) => written.constant(at),
        Ty::Raw(e) => format!("Raw<{}>", show(e)),
        Ty::Ref(e) => format!("&{}", show(e)),
        Ty::Lent(e) => format!("lends {}", show(e)),
        Ty::Mut(e) => format!("mut {}", show(e)),
        Ty::Lends(e) => format!("lends {}", show(e)),
        Ty::Struct(d, ts, _) => {
            written
                .structure(*d, ts, &show)
                .unwrap_or_else(|| match ts.is_empty() {
                    true => item_path(d.0, names),
                    false => format!("{}<{}>", item_path(d.0, names), list(ts)),
                })
        }
        Ty::Fn(ps, r, _) => format!("({}) -> {}", list(ps), show(r)),
        Ty::Clo(c) => match &**c {
            CloRef::Item(f) => format!("closure {}", item_path(f.decl.0, names)),
            CloRef::Lambda(..) => "lambda".into(),
        },
        Ty::Param(i) => written.param(*i),
        Ty::Walked(e, _) => format!("a field of {}", show(e)),
        Ty::Dom(d) => written.domain(d),
        Ty::Var(i) => format!("_{i}"),
        Ty::Error(_) => "<error>".into(),
        Ty::Hole => "_".into(),
    }
}

impl Show for Ty {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.field("ty", Val::Text(ty_text(self, names)));
    }
}

/// The body a lambda sits in, its context copy and which lambda of that body it is.
impl Show for LambdaId {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        match self.owner {
            BodyOf::Top(_) => out.item("top".into()),
            BodyOf::Fn(f) => f.show(names, out),
            BodyOf::Const(c) => c.show(names, out),
        }
        if self.copy != 0 {
            out.field("copy", Val::from(self.copy));
        }
        out.field("lambda", Val::from(self.n));
    }
}

macro_rules! items {
    ($($t:ident),*) => {$(
        impl Show for $t {
            fn show(&self, names: &dyn Names, out: &mut Shown) {
                self.0.show(names, out);
            }
        }
    )*};
}
items!(FnId, StructId, TraitId, TopValueId, ImplId);

impl Show for crate::intr::Scalar {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        use crate::intr::Scalar as S;
        let v = match *self {
            S::Int(n) => n.to_string(),
            S::U64(n) => n.to_string(),
            S::I128(n) => n.to_string(),
            S::F64(bits) => f64::from_bits(bits).to_string(),
            S::Bool(b) => b.to_string(),
            S::Char(c) => format!("{:?}", c as char),
        };
        out.field("value", Val::Text(v));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_base::ids::ItemNo;
    use cpl_base::show::NoNames;

    #[test]
    fn a_type_reads_as_written() {
        let t = Ty::Fn(
            vec![Ty::Int, Ty::Mut(Box::new(Ty::Range(0, 9)))],
            Box::new(Ty::Struct(StructId(ItemNo(1)), vec![Ty::Bool], vec![])),
            crate::ty::SetTy::Var(0),
        );
        assert_eq!(
            ty_text(&t, &NoNames),
            "(Int, mut 0..=9) -> #0000000000000001<Bool>"
        );
    }
}
