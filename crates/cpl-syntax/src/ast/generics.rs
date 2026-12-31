//! Generic parameters and their inline or `where` constraints.
use super::read::{after, before, child, children, has};
use super::{AstNode, Bound, GenericParam, GenericParams, TokenKind, Type, WhereClause, WherePred};

impl GenericParams {
    pub fn params(&self) -> impl Iterator<Item = GenericParam> + '_ {
        children(&self.0)
    }
}

impl GenericParam {
    pub fn is_const(&self) -> bool {
        has(&self.0, TokenKind::Const)
    }

    pub fn is_domain(&self) -> bool {
        has(&self.0, TokenKind::Domain)
    }

    pub fn bound(&self) -> Option<Bound> {
        child(&self.0)
    }

    /// `Int` in `const N: Int`.
    pub fn ty(&self) -> Option<Type> {
        before(&self.0, TokenKind::Eq)
    }

    /// `Int` in `U = Int`.
    pub fn default(&self) -> Option<Type> {
        after(&self.0, TokenKind::Eq)
    }
}

impl Bound {
    pub fn types(&self) -> impl Iterator<Item = Type> + '_ {
        children(&self.0)
    }

    /// Each constraint as written. In `<G: Next<V>>` the tree keeps `>>`
    /// as one token under `Next`, but its second half closes GenericParams.
    pub fn written_types(&self) -> impl Iterator<Item = String> + '_ {
        let shared_close = self
            .0
            .ancestors()
            .find_map(GenericParams::cast)
            .filter(|params| !has(params.syntax(), TokenKind::Gt))
            .map(|params| params.syntax().span().end);
        self.types().map(move |ty| {
            let node = ty.syntax();
            let mut text = node.text();
            if shared_close == Some(node.span().end) && text.ends_with(">>") {
                text.pop();
            }
            text
        })
    }
}

impl WhereClause {
    pub fn preds(&self) -> impl Iterator<Item = WherePred> + '_ {
        children(&self.0)
    }
}

impl WherePred {
    pub fn ty(&self) -> Option<Type> {
        child(&self.0)
    }

    pub fn bound(&self) -> Option<Bound> {
        child(&self.0)
    }
}
