//! A trait alias's `where Self.Arc: Weighted<W>`, read from the path's segments, so no later
//! stage takes `Self.Arc` apart by its spelling (check arch.no-text-decisions).
use super::forms::{Reader, TyForm};
use crate::sym::Sym;
use cpl_next_syntax::ast;

/// `assoc` is `Arc` when the path is `Self` and one name; `written` is the whole path, for the
/// error when it is not.
#[derive(Clone, Debug, PartialEq)]
pub struct AliasWhere {
    pub assoc: Option<Sym>,
    pub written: Sym,
    pub tr: TyForm,
}

impl Reader<'_> {
    pub(super) fn alias_wheres(&mut self, w: Option<ast::WhereClause>) -> Vec<AliasWhere> {
        let own_self = self.syms.intern("Self");
        let mut out = Vec::new();
        for p in w.iter().flat_map(|w| w.preds().collect::<Vec<_>>()) {
            let Some(ast::Type::Path(t)) = p.ty() else {
                continue;
            };
            let segs: Vec<Sym> = t.segments().map(|s| self.syms.intern(s.text())).collect();
            let assoc = (segs.len() == 2 && segs[0] == own_self).then(|| segs[1]);
            let written = self.syms.intern(&crate::cycles::path_text(&t));
            for tr in p.bound().iter().flat_map(|b| b.types().collect::<Vec<_>>()) {
                out.push(AliasWhere {
                    assoc,
                    written,
                    tr: TyForm::Written(tr),
                });
            }
        }
        out
    }
}
