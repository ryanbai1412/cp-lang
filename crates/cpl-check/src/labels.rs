//! A loop's label and its `else:` (R01.7.2): a flag per such loop, which a `break` that leaves
//! it sets. The `else` runs when the flag is still clear; a labelled break from inside inner
//! loops leaves each of them in turn, so their `else`s are skipped too.
use super::*;

pub(super) struct Frame {
    label: Option<String>,
    flag: VarRef,
    /// `Infer::loops` inside the loop.
    depth: u32,
    /// How many `break`s leave it.
    hits: u32,
}

impl Infer<'_> {
    pub(super) fn framed_loop(&mut self, s: &next::Stmt, out: &mut Vec<TStmt>) {
        let span = self.at(s);
        let (label, else_body) = match s {
            next::Stmt::For(f) => (f.label(), f.else_clause()),
            next::Stmt::While(w) => (w.label(), w.else_clause()),
            _ => (None, None),
        };
        let label = label.map(|l| l.text().to_string());
        let else_body = else_body.and_then(|e| e.block());
        let framed = label.is_some() || else_body.is_some();
        if framed {
            let flag = self.temp(&format!("$broke{}", span.start), Ty::Bool);
            out.push(TStmt::Let(flag, boolean(false, span)));
            self.b.env.loop_frames.push(Frame {
                label,
                flag,
                depth: self.b.env.loops + 1,
                hits: 0,
            });
        }
        let before = self.frame_hits();
        let was = self.b.env.framed.replace(span.start);
        self.stmt(s, out);
        self.b.env.framed = was;
        let own = if framed {
            self.b.env.loop_frames.pop()
        } else {
            None
        };
        self.leave_broken(&before, span, out);
        if let (Some(f), Some(e)) = (own, else_body) {
            let b = self.block(&e, None);
            let clear = TExpr {
                kind: TK::Not(Box::new(read(f.flag, span))),
                ty: Ty::Bool,
                span,
            };
            out.push(TStmt::Expr(when(clear, b, span)));
        }
    }
    /// How many `break`s leave each loop frame so far, for [`Self::leave_broken`].
    pub(super) fn frame_hits(&self) -> Vec<u32> {
        self.b.env.loop_frames.iter().map(|f| f.hits).collect()
    }
    /// A labelled break from an inner loop, written since `before`, to a loop around it leaves
    /// the loop this sits in too.
    pub(super) fn leave_broken(&self, before: &[u32], span: Span, out: &mut Vec<TStmt>) {
        let left = (self.b.env.loop_frames.iter().zip(before)).filter(|(f, b)| f.hits > **b);
        for (f, _) in left {
            let then = TExpr {
                kind: TK::Block(vec![TStmt::Break], None),
                ty: Ty::Unit,
                span,
            };
            out.push(TStmt::Expr(when(read(f.flag, span), then, span)));
        }
    }
    /// `break`, or `break 'name` to the loop of that label around it.
    /// An unlabelled `continue`: to the innermost loop of this fn or lambda (R05.10.7).
    pub(super) fn continue_here(&mut self, span: Span, out: &mut Vec<TStmt>) {
        if self.b.env.loops == 0 {
            let msg = &cpl_diag::msgs::check::UNSUPPORTED_NO_LOOP_TO_LEAVE;
            self.said(span, msg, &[&"continue"]);
        } else if !self.exits_a_walk(span) {
            out.push(TStmt::Continue)
        }
    }
    pub(super) fn break_to(&mut self, label: Option<&str>, span: Span, out: &mut Vec<TStmt>) {
        let at = match label {
            None => (self.b.env.loop_frames.last())
                .filter(|f| f.depth == self.b.env.loops)
                .map(|_| self.b.env.loop_frames.len() - 1),
            Some(l) => {
                let at =
                    (self.b.env.loop_frames.iter()).rposition(|f| f.label.as_deref() == Some(l));
                if at.is_none() {
                    let code = cpl_diag::codes::UNRESOLVED_NAME;
                    let text = format!("no loop around this `break` is labelled `{l}`");
                    return self.err(span, Msg::verdict(code, text));
                }
                at
            }
        };
        if label.is_none() && self.b.env.loops == 0 {
            return self.said(
                span,
                &cpl_diag::msgs::check::UNSUPPORTED_NO_LOOP_TO_LEAVE,
                &[&"break"],
            );
        }
        if let Some(i) = at {
            self.b.env.loop_frames[i].hits += 1;
            let flag = self.b.env.loop_frames[i].flag;
            out.push(TStmt::Assign(read(flag, span), boolean(true, span)));
        }
        out.push(TStmt::Break);
    }
}

fn boolean(b: bool, span: Span) -> TExpr {
    TExpr {
        kind: TK::Bool(b),
        ty: Ty::Bool,
        span,
    }
}
fn read(v: VarRef, span: Span) -> TExpr {
    TExpr {
        kind: TK::Var(v),
        ty: Ty::Bool,
        span,
    }
}
/// `if cond: then`, with no value.
fn when(cond: TExpr, then: TExpr, span: Span) -> TExpr {
    let none = TExpr {
        kind: TK::Block(Vec::new(), None),
        ty: Ty::Unit,
        span,
    };
    TExpr {
        kind: TK::If(Box::new(cond), Box::new(then), Box::new(none)),
        ty: Ty::Unit,
        span,
    }
}
