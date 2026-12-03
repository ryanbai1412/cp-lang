//! The type parameters a bound that leaves its trait's arguments out adds (R08.4.1).
use super::*;

pub(super) type Hidden = Vec<(HiddenOf, std::ops::Range<usize>)>;

/// The parameters each bound that leaves its trait's arguments out takes, at `generics`' end:
/// `heads` holds each bound's parameter, its place among that parameter's bounds, its trait and
/// how many arguments it writes.
pub(super) fn hidden_params(
    d: &mut Decls,
    heads: &[(Sym, usize, TraitId, usize)],
    generics: &mut Vec<Sym>,
) -> Hidden {
    let mut hidden = Vec::new();
    for &(param, j, tr, written) in heads {
        let n = d.traits[tr].defaults.len();
        let first_assoc = n - d.traits[tr].assoc.len();
        if written < n && (written >= first_assoc || d.traits[tr].defaults[written].is_none()) {
            let k = generics.len();
            let assoc = d.traits[tr].assoc.clone();
            for p in written..n {
                let name = match p.checked_sub(first_assoc) {
                    Some(a) => format!("{}.{}", d.syms.text(param), assoc[a]),
                    None => format!("{}.hidden", k + p - written),
                };
                generics.push(d.syms.intern(&name));
            }
            hidden.push((HiddenOf::Head(param, j), k..generics.len()));
            // An associated type's own bound leaves that trait's associated types out too.
            let bounds = d.traits[tr].assoc_bounds.clone();
            for (a, ab) in bounds {
                let p = a - 1;
                if p < written.max(first_assoc) {
                    continue;
                }
                let (bn, bassoc) = (
                    d.traits[ab.tr].defaults.len(),
                    d.traits[ab.tr].assoc.clone(),
                );
                if ab.args.len() >= bn {
                    continue;
                }
                let at = generics.len();
                let owner = d.syms.text(generics[k + p - written]).to_string();
                for q in ab.args.len()..bn {
                    let name = match q.checked_sub(bn - bassoc.len()) {
                        Some(b) => format!("{owner}.{}", bassoc[b]),
                        None => format!("{owner}.hidden{q}"),
                    };
                    generics.push(d.syms.intern(&name));
                }
                hidden.push((HiddenOf::Assoc(k + p - written, ab.tr), at..generics.len()));
            }
        }
    }
    hidden
}
