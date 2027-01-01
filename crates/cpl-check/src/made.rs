//! `type Z = Mod(p)`: a type made from values where the program writes it (R03.5.1, R11.1.1).

use super::*;

impl Infer<'_> {
    /// `type Z = Mod(p)`: each value is a fresh singleton domain `p..=p`, its value in that
    /// domain's `$lo` slot, so `Z` is `Mod<Dom(i)>` and a body's `P` reads the slot (R13.2.12).
    pub(super) fn type_stmt(&mut self, a: &next::TypeAlias, out: &mut Vec<TStmt>) {
        let span = self.at(a);
        let Some((name, path, values)) = type_values(a) else {
            return;
        };
        let sym = self.b.env.syms.intern(self.syms, &name);
        let found = (path.last()).and_then(|n| self.struct_named(self.b.module, n));
        let Some(d) = found else {
            let msg = format!("unknown type `{}`", path.join("."));
            let said = self.fail(span, Msg::verdict(cpl_diag::codes::UNKNOWN_TYPE, msg));
            self.b.env.types.push((sym, Ty::Error(said)));
            return;
        };
        if let Some(next::Type::Path(p)) = a.ty() {
            let last = p.segments().last();
            (last.into_iter())
                .for_each(|t| self.resolve(Self::tok(&t), Resolution::Type(TypeRef::Struct(d))));
        }
        let generics = self.items.s(d).generics.clone();
        if values.len() != generics.len() {
            let (path, takes, found) = (path.join("."), generics.len(), values.len());
            let msg = format!("`{path}` takes {takes} values, found {found}");
            let said = self.fail(span, Msg::verdict(cpl_diag::codes::WRONG_ARG_COUNT, msg));
            self.b.env.types.push((sym, Ty::Error(said)));
            return;
        }
        // At the top level, the domains the program's declarations already name `Z` by.
        let mut named = Vec::new();
        if let (None, Some(Ty::Struct(_, ts, _))) = (self.b.decl, self.doms.top_dom(sym)) {
            named = ts.clone();
        }
        let mut given = Vec::new();
        for (j, (v, g)) in values.iter().zip(&generics).enumerate() {
            let v = self.expr_as_typed(v, Some(&Ty::Int));
            let at = v.span;
            let held = self.slot(Ty::Int, "$value");
            out.push(TStmt::Let(held, v));
            let int = |kind| TExpr {
                kind,
                ty: Ty::Int,
                span: at,
            };
            let one_past = TK::Bin(
                BinOp::Add,
                Box::new(int(TK::Var(held))),
                Box::new(int(TK::Int(1))),
            );
            // No name finds it: `Z` holds it. `Z.P` is what a message calls it.
            let shown = [name.as_str(), g.as_str()].join(".");
            let lo = int(TK::Var(held));
            let info = self.domain_info(&shown, lo, int(one_past), (None, None), span, out);
            let mut reuse = None;
            if let Some(Ty::Dom(k)) = named.get(j) {
                reuse = self.sticky.domains[k].name.is_empty().then(|| k.clone());
            }
            let i = match reuse {
                Some(k) => {
                    self.sticky.domains[&k] = info;
                    k
                }
                None => self.add_domain(info),
            };
            self.b.env.block_doms.push(i.clone());
            given.push(Ty::Dom(i));
        }
        self.b
            .env
            .types
            .push((sym, Ty::Struct(d, given, Vec::new())));
        (a.name().into_iter()).for_each(|n| self.binds_type(&n));
    }
    /// `Z`, the type `type Z = Mod(p)` made: in a fn as well, which the program's declarations
    /// name it by (R03.5.1).
    pub(super) fn made_type(&self, n: &str) -> Option<Ty> {
        if let Some(t) = self.b.made_type(self.syms, n) {
            return Some(t);
        }
        let t = self.b_doms().get(&self.b.env.syms.of(self.syms, n)?)?;
        let Ty::Struct(d, ts, _) = t else {
            return None;
        };
        (!self.is_product(*d, ts.len())).then(|| t.clone())
    }
    /// The product domain named `sym`: its tuple or record type (R04.2.10).
    pub(super) fn product_named(&self, sym: Option<Sym>) -> Option<Ty> {
        let t = self.b_doms().get(&sym?)?;
        let Ty::Struct(d, ts, _) = t else {
            return None;
        };
        self.is_product(*d, ts.len()).then(|| t.clone())
    }
    /// Whether struct `d` with `n` arguments is a tuple or a record: a product domain's type.
    fn is_product(&self, d: cpl_ty::ty::StructId, n: usize) -> bool {
        self.shapes.tuple(n) == Some(d) || self.shapes.record_fields(d).is_some()
    }
}

/// `type Z = Mod(p)`'s name, the path of the type it names and the values it gives.
fn type_values(a: &next::TypeAlias) -> Option<(String, Vec<String>, Vec<next::Expr>)> {
    let (Some(name), Some(next::Type::Path(p))) = (a.name(), a.ty()) else {
        return None;
    };
    let path = p.segments().map(|t| t.text().to_string()).collect();
    let values = (p.args().iter())
        .flat_map(|l| l.args().collect::<Vec<_>>())
        .filter_map(|x| x.value())
        .collect();
    Some((name.text().to_string(), path, values))
}

impl Env {
    pub(super) fn local_type(&self, name: Sym) -> Option<&Ty> {
        self.types
            .iter()
            .rev()
            .find(|(s, _)| *s == name)
            .map(|(_, t)| t)
    }
}

impl Body {
    /// The type `type Z = Mod(p)` made, by its name `n` (R03.5.1).
    pub(super) fn made_type(&self, syms: &dyn cpl_items::sym::SymLookup, n: &str) -> Option<Ty> {
        self.env.local_type(self.env.syms.of(syms, n)?).cloned()
    }
}
