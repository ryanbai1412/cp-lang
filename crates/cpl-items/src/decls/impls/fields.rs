//! Whether an impl's bounds hold at its type arguments, its field-wise ones field by field.
use super::*;

impl Impls<'_> {
    /// Whether impl `im`'s bounds hold at its type arguments `targs` (`holds`).
    pub(in crate::decls) fn bounds_hold(
        &self,
        im: &ImplDecl,
        targs: &[Ty],
        path: &mut SearchPath,
    ) -> bool {
        let sub = Subst {
            tys: targs,
            sets: &[],
        };
        if !self.fields_hold(im, targs, path) {
            return false;
        }
        (im.bounds.iter()).all(|(i, b)| {
            let b = TraitRef {
                tr: b.tr,
                args: b.args.iter().map(|x| sub.ty(x)).collect(),
            };
            targs.get(*i).is_none_or(|a| self.holds_in(a, &b, path))
        })
    }
    /// `im`'s field-wise bounds at `targs` (R08.2.13): each field of a struct meets the
    /// trait, at the paired type's same field for `fields(T)` in its arguments. A type not a
    /// plain struct by now is the walk's to refuse, so it holds here.
    fn fields_hold(&self, im: &ImplDecl, targs: &[Ty], path: &mut SearchPath) -> bool {
        let sub = Subst {
            tys: targs,
            sets: &[],
        };
        let fields = |t: &Ty| {
            let Ty::Struct(s, ts, _) = t else {
                return None;
            };
            let d = self.items.s(*s);
            let sub = Subst { tys: ts, sets: &[] };
            (d.variants.is_empty()).then(|| d.fields.iter().map(|(_, f)| sub.ty(f)).collect())
        };
        im.field_bounds.iter().all(|b| {
            let Some(own): Option<Vec<Ty>> = targs.get(b.param).and_then(fields) else {
                return true;
            };
            let mut paired = Vec::new();
            for a in &b.tr.args {
                let Ty::Walked(x, _) = a else {
                    paired.push(None);
                    continue;
                };
                let Some(fs) = fields(&sub.ty(x)) else {
                    return true;
                };
                if fs.len() != own.len() {
                    return false;
                }
                paired.push(Some(fs));
            }
            own.iter().enumerate().all(|(k, f)| {
                let args = (b.tr.args.iter().zip(&paired))
                    .map(|(a, p)| p.as_ref().map_or_else(|| sub.ty(a), |fs| fs[k].clone()))
                    .collect();
                self.holds_in(f, &TraitRef { tr: b.tr.tr, args }, path)
            })
        })
    }
}
