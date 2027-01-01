//! How a diagnostic writes a type: in the program's own syntax, past what inference solved.

use super::*;

/// The role structs a diagnostic writes in the program's own syntax: `?T`, `[D]T`, `(A, B)`.
#[derive(Clone, Copy)]
pub struct Sugar<'a> {
    pub option: Option<StructId>,
    pub array: Option<StructId>,
    pub tuple: &'a dyn Fn(StructId) -> bool,
}

/// How a diagnostic writes `t`, once `resolve` has looked through what inference has solved:
/// `domains` and `generics` name the domains and type parameters in scope.
pub fn show_ty(
    items: &dyn cpl_items::views::Items,
    sugar: Sugar,
    domains: &crate::Domains,
    generics: &[Sym],
    resolve: &dyn Fn(&Ty) -> Ty,
    t: &Ty,
) -> String {
    let show = |t: &Ty| show_ty(items, sugar, domains, generics, resolve, t);
    match resolve(t) {
        Ty::Walked(e, _) => format!("a field of {}", show(&e)),
        Ty::Int => "Int".into(),
        Ty::Range(lo, i64::MAX) => format!("{lo}.."),
        Ty::Range(lo, hi) => format!("{lo}..={hi}"),
        Ty::RangeOf(_) => "a range with run-time ends".into(),
        Ty::AnyRange(_) => "_..=_".into(),
        Ty::RangeEnds { lo, hi, inclusive } => {
            let end = |e: &cpl_ty::ty::End| match e {
                cpl_ty::ty::End::Lit(k) => k.to_string(),
                cpl_ty::ty::End::Of(t) => show(t),
                cpl_ty::ty::End::Global { id, .. } => (items.top_name(*id))
                    .map_or_else(|| format!("{id:?}"), |s| items.text(s).into()),
            };
            let dots = if inclusive { "..=" } else { ".." };
            format!("{}{dots}{}", end(&lo), end(&hi))
        }
        Ty::RangeTo(d, m, lo, k) => {
            let k = match k {
                0 => String::new(),
                k if k > 0 => format!(" + {k}"),
                k => format!(" - {}", -k),
            };
            lo.to_string() + &format!("..={}.{}{k}", show(&d), items.f(m).name)
        }
        Ty::Const(cpl_ty::ty::ConstArg::Int(k)) => k.to_string(),
        Ty::Const(cpl_ty::ty::ConstArg::At(_)) => "a constant".into(),
        Ty::Bool => "Bool".into(),
        Ty::Char => "Char".into(),
        Ty::U64 => "U64".into(),
        Ty::I128 => "I128".into(),
        Ty::F64 => "F64".into(),
        Ty::Unit => "()".into(),
        Ty::Raw(e) => format!("Raw<{}>", show(&e)),
        Ty::Mut(e) => format!("mut {}", show(&e)),
        Ty::Lends(e) => format!("lends {}", show(&e)),
        Ty::Ref(e) => format!("&{}", show(&e)),
        Ty::Lent(e) => show(&e),
        Ty::Struct(d, ts, _) => show_struct(items, sugar, resolve, &show, d, &ts),
        Ty::Fn(ps, r, _) => format!(
            "({}) -> {}",
            ps.iter().map(&show).collect::<Vec<_>>().join(", "),
            show(&r)
        ),
        Ty::Clo(_) => "a function".into(),
        Ty::Param(i) => (generics.get(i)).map_or("?".into(), |g| items.text(*g).to_string()),
        Ty::Dom(d) => domains[&d].shown(),
        Ty::Var(_) | Ty::Hole => "_".into(),
        Ty::Error(_) => "<error>".into(),
    }
}

/// How a diagnostic writes struct `d` at `ts`: the option, array and tuple structs as their
/// sugar, a record by its fields, any other by its name.
fn show_struct(
    items: &dyn cpl_items::views::Items,
    sugar: Sugar,
    resolve: &dyn Fn(&Ty) -> Ty,
    show: &dyn Fn(&Ty) -> String,
    d: StructId,
    ts: &[Ty],
) -> String {
    let list = |ts: &[Ty]| ts.iter().map(show).collect::<Vec<_>>().join(", ");
    if Some(d) == sugar.option {
        return format!("?{}", show(&ts[0]));
    }
    if Some(d) == sugar.array && ts.len() == 2 {
        let at = match resolve(&ts[0]) {
            Ty::Range(0, hi) if hi < i64::MAX => (hi + 1).to_string(),
            Ty::Struct(k, ks, _) if (sugar.tuple)(k) => list(&ks),
            k => show(&k),
        };
        return format!("[{at}]{}", show(&ts[1]));
    }
    if ts.len() > 1 && (sugar.tuple)(d) {
        return format!("({})", list(ts));
    }
    let n = &items.s(d).name;
    if let Some(name) = items.s(d).local_name {
        return items.text(name).to_string();
    }
    if items.s(d).record {
        let fields = items.s(d).fields.iter().zip(ts);
        let fs: Vec<String> =
            (fields.map(|((f, _), t)| format!("{}: {}", items.text(*f), show(t)))).collect();
        return format!("({})", fs.join(", "));
    }
    match ts.is_empty() {
        true => n.clone(),
        false => format!("{n}<{}>", list(ts)),
    }
}
