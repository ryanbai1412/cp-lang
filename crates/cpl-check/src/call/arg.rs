//! A call's arguments as the checker reads them.
use super::*;

/// One argument of a call: written (`f(x)`, `f(k: x)`, `f(mut x)`), given by a form that
/// calls a member for the program, as `..r without (u, v)` does, or checked already, as
/// `g[i].m(x)` checks `x` before it lends the cell.
#[derive(Clone)]
pub(crate) struct CallArg {
    pub label: Option<String>,
    pub value: ArgValue,
    pub mutable: bool,
    pub at: Span,
    /// Where the source writes its label; a label a form gives has none.
    pub label_at: Option<Span>,
    /// Its label token's id, when the source writes one.
    pub label_id: Option<NodeId>,
    /// Its own id, when the source writes it: where a punned `by:` reads its variable.
    pub id: Option<NodeId>,
}

/// What an argument gives.
#[derive(Clone)]
pub(crate) enum ArgValue {
    Written(next::Expr),
    Checked(Box<TExpr>),
    /// `f(by:)`: the variable its label names.
    Punned,
    /// The parser found it missing and has said so.
    Missing,
}

impl CallArg {
    pub(crate) fn of(a: &next::Arg) -> CallArg {
        let label = a.label().map(|t| t.text().to_string());
        CallArg {
            mutable: a.is_mut(),
            label_at: a.label().map(|t| t.span()),
            label_id: a.label().and_then(|t| t.id()),
            id: Some(a.syntax().id()),
            ..CallArg::labelled(label, a.value(), a.syntax().span())
        }
    }
    /// An argument written without a label: `x` of `f(x)`.
    pub(crate) fn plain(x: &next::Expr) -> CallArg {
        CallArg::labelled(None, Some(x.clone()), x.syntax().span())
    }
    /// An argument a form gives with `label`, its value `None` when it is punned (`by:`) or,
    /// unlabelled, missing.
    pub(crate) fn labelled(label: Option<String>, value: Option<next::Expr>, at: Span) -> CallArg {
        let value = match (value, &label) {
            (Some(x), _) => ArgValue::Written(x),
            (None, Some(_)) => ArgValue::Punned,
            (None, None) => ArgValue::Missing,
        };
        CallArg {
            label,
            value,
            mutable: false,
            at,
            label_at: None,
            label_id: None,
            id: None,
        }
    }
    /// An argument checked already, which the callee coerces as it does any other.
    pub(crate) fn held(label: Option<String>, v: TExpr, at: Span) -> CallArg {
        CallArg {
            label,
            value: ArgValue::Checked(Box::new(v)),
            mutable: false,
            at,
            label_at: None,
            label_id: None,
            id: None,
        }
    }
    /// Where its value is written: the value, else the whole argument.
    pub(crate) fn value_at(&self) -> Span {
        self.written().map_or(self.at, |x| x.syntax().span())
    }
    /// Its expression, when it was written: what a test of an argument's shape reads.
    pub(crate) fn written(&self) -> Option<&next::Expr> {
        match &self.value {
            ArgValue::Written(x) => Some(x),
            ArgValue::Checked(_) | ArgValue::Punned | ArgValue::Missing => None,
        }
    }
}
