//! Which binder each name read meets by scope alone (plan/next/design/check.md §6.5): the
//! part of name resolution that needs no types. A `PascalCase` word a pattern holds may be a
//! variant, which only its scrutinee's type says, so it hides what it shadows and is met by no
//! read here; so is a nested fn's name.

use crate::ast::{AstNode, FnDecl, LetStmt, NameRef, Param, ParamList, Pattern};
use crate::file::NodeKind;
use crate::tree::{SyntaxNode, SyntaxToken};
use cpl_base::ids::NodeId;

/// A read of a local and the binder token that declares what it names.
#[derive(Clone, Debug)]
pub struct Meet {
    pub read: SyntaxToken,
    pub binder: SyntaxToken,
}

/// Each name read under `root` that meets a local binder, in source order.
pub fn meets(root: &SyntaxNode) -> Vec<Meet> {
    let mut s = Scopes {
        frames: vec![Vec::new()],
        out: Vec::new(),
    };
    s.node(root);
    s.out.sort_by_key(|m| m.read.span().start);
    s.out
}

/// What scope alone says of an item's name tokens (check.md §6.5): each read of a local and
/// the binder it meets, by item-relative node id, ordered by read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameFacts {
    pub locals: Vec<(NodeId, NodeId)>,
}

impl NameFacts {
    /// The name facts of the item whose syntax is `root`.
    pub fn of(root: &SyntaxNode) -> NameFacts {
        let mut locals: Vec<(NodeId, NodeId)> = (meets(root).into_iter())
            .filter_map(|m| Some((m.read.id()?, m.binder.id()?)))
            .collect();
        locals.sort_by_key(|&(read, _)| read);
        NameFacts { locals }
    }
    /// The binder the read at `read` meets, when scope decides it.
    pub fn binder(&self, read: NodeId) -> Option<NodeId> {
        let at = self.locals.binary_search_by_key(&read, |&(r, _)| r).ok()?;
        Some(self.locals[at].1)
    }
}

/// The local reads scope alone decides, by count: a query's answer as an agent reads it.
impl cpl_base::show::Show for NameFacts {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("locals", self.locals.len());
    }
}

struct Scopes {
    /// Each open scope's names, innermost last: the binder, or `None` for a name that hides
    /// what it shadows but is no local.
    frames: Vec<Vec<(String, Option<SyntaxToken>)>>,
    out: Vec<Meet>,
}

impl Scopes {
    fn within(&mut self, f: impl FnOnce(&mut Self)) {
        self.frames.push(Vec::new());
        f(self);
        self.frames.pop();
    }

    fn bind(&mut self, name: &str, binder: Option<SyntaxToken>) {
        let frame = self.frames.last_mut().expect("the root frame stays open");
        frame.push((name.to_owned(), binder));
    }

    fn read(&mut self, t: SyntaxToken) {
        let met = (self.frames.iter().rev())
            .flat_map(|f| f.iter().rev())
            .find(|(n, _)| n == t.text());
        if let Some((_, Some(binder))) = met {
            let binder = binder.clone();
            self.out.push(Meet { read: t, binder });
        }
    }

    fn children(&mut self, n: &SyntaxNode) {
        n.children().for_each(|c| self.node(&c));
    }

    /// Walks every child of `n` but its patterns, then binds those.
    fn then_bind(&mut self, n: &SyntaxNode) {
        let (pats, rest): (Vec<_>, Vec<_>) = n
            .children()
            .partition(|c| Pattern::cast(c.clone()).is_some());
        rest.iter().for_each(|c| self.node(c));
        pats.into_iter()
            .filter_map(Pattern::cast)
            .for_each(|p| self.pattern(&p));
    }

    fn pattern(&mut self, p: &Pattern) {
        match p {
            Pattern::Path(p) => match p.binding() {
                Some(w) if w.text().starts_with(|c: char| c.is_ascii_uppercase()) => {
                    self.bind(w.text(), None)
                }
                Some(w) => self.bind(w.text(), Some(w.clone())),
                None => (p.args().iter())
                    .flat_map(|a| a.patterns())
                    .for_each(|p| self.pattern(&p)),
            },
            Pattern::Tuple(t) => t.patterns().for_each(|p| self.pattern(&p)),
            Pattern::Paren(p) => p.pattern().iter().for_each(|p| self.pattern(p)),
            Pattern::Record(r) => r.fields().for_each(|f| match (f.pattern(), f.name()) {
                (Some(p), _) => self.pattern(&p),
                (None, Some(w)) => self.bind(w.text(), Some(w.clone())),
                (None, None) => {}
            }),
            // Each alternative binds the same names; the first declares them.
            Pattern::Or(o) => o.alternatives().take(1).for_each(|p| self.pattern(&p)),
            Pattern::Wildcard(_) | Pattern::Literal(_) => {}
        }
    }

    /// A fn's parameters in order: each sees those before it.
    fn params(&mut self, list: &SyntaxNode) {
        for c in list.children() {
            let Some(p) = Param::cast(c.clone()) else {
                self.node(&c);
                continue;
            };
            p.ty().iter().for_each(|t| self.node(t.syntax()));
            p.default().iter().for_each(|d| self.node(d.syntax()));
            match (p.pattern(), p.name()) {
                (Some(pat), _) => self.pattern(&pat),
                (None, Some(w)) => self.bind(w.text(), Some(w.clone())),
                (None, None) => {}
            }
        }
    }

    fn lambda_params(&mut self, list: &SyntaxNode) {
        let Some(list) = ParamList::cast(list.clone()) else {
            return;
        };
        for p in list.lambda_params() {
            p.ty.iter().for_each(|t| self.node(t.syntax()));
            self.pattern(&p.pattern);
        }
    }

    fn node(&mut self, n: &SyntaxNode) {
        use NodeKind as K;
        let k = n.kind();
        if k == K::NameRef {
            if let Some(t) = NameRef::cast(n.clone()).and_then(|r| r.ident()) {
                self.read(t);
            }
        } else if matches!(k, K::Block | K::BlockExpr) {
            self.within(|s| s.children(n));
        } else if k == K::LetStmt && LetStmt::cast(n.clone()).is_some() {
            self.then_bind(n);
        } else if matches!(k, K::LetCond | K::ForClause | K::CompClause) {
            self.clause(n);
        } else if k == K::FnDecl {
            if let Some(w) = FnDecl::cast(n.clone()).and_then(|f| f.name()) {
                self.bind(w.text(), None);
            }
            self.with_params(n, Self::params);
        } else if matches!(k, K::LambdaExpr | K::TableExpr) {
            self.with_params(n, Self::lambda_params);
        } else if matches!(k, K::CompExpr | K::GeneratorExpr) {
            // The clauses bind what the value, written first, reads.
            self.within(|s| {
                let (clauses, rest): (Vec<_>, Vec<_>) =
                    n.children().partition(|c| c.kind() == K::CompClause);
                clauses.iter().chain(&rest).for_each(|c| s.node(c));
            });
        } else if matches!(
            k,
            K::ForStmt | K::WhileStmt | K::IfStmt | K::IfExpr | K::ElifClause | K::MatchArm
        ) {
            // What a loop's or a test's clauses bind is seen by its body, not its `else`.
            let (elses, rest): (Vec<_>, Vec<_>) =
                (n.children()).partition(|c| matches!(c.kind(), K::ElseClause | K::ElifClause));
            self.within(|s| {
                for c in &rest {
                    match Pattern::cast(c.clone()) {
                        Some(p) => s.pattern(&p),
                        None => s.node(c),
                    }
                }
            });
            elses.iter().for_each(|c| self.node(c));
        } else {
            self.children(n);
        }
    }

    /// `n`'s children in a scope of its own, its parameter list bound by `bind`.
    fn with_params(&mut self, n: &SyntaxNode, bind: fn(&mut Self, &SyntaxNode)) {
        self.within(|s| {
            for c in n.children() {
                if c.kind() == NodeKind::ParamList {
                    bind(s, &c);
                } else {
                    s.node(&c);
                }
            }
        });
    }

    /// `p in xs if f` or `let p = v`: the value, then the binding, then the filters.
    fn clause(&mut self, n: &SyntaxNode) {
        let pats: Vec<_> = n.children().filter_map(Pattern::cast).collect();
        let at = |c: &SyntaxNode| {
            pats.first()
                .is_none_or(|p| c.span().start < p.syntax().span().start)
        };
        let (before, after): (Vec<_>, Vec<_>) = (n.children())
            .filter(|c| Pattern::cast(c.clone()).is_none())
            .partition(|c| !at(c));
        // `in xs` follows its pattern; walk it before binding.
        after
            .iter()
            .filter(|c| c.kind() != NodeKind::Condition)
            .for_each(|c| self.node(c));
        before.iter().for_each(|c| self.node(c));
        pats.iter().for_each(|p| self.pattern(p));
        after
            .iter()
            .filter(|c| c.kind() == NodeKind::Condition)
            .for_each(|c| self.node(c));
    }
}

#[cfg(test)]
mod tests {
    /// Each read meets the nearest binder written before it in an enclosing scope: a `let`'s value
    /// reads the outer name, a comprehension's value its clause, an arm its pattern, a loop's
    /// `else` not its clause, and a `PascalCase` pattern word, maybe a variant, hides what it
    /// shadows (check.md §6.5).
    #[test]
    fn a_read_meets_the_binder_its_scope_says() {
        let src = "fn f(a: Int, b: 0..a) -> Int:\n    let a = a + 1\n    let xs = [x * a for x in 0..b]\n    for y in xs:\n        print(y)\n    else:\n        print(y)\n    match a:\n        n if n > 0 => n\n        Big => Big\n";
        let file = crate::parse(src);
        let line = |at: u32| src[..at as usize].matches('\n').count() + 1;
        let got: Vec<_> = (super::meets(&file.root).iter())
            .map(|m| {
                (
                    m.read.text().to_owned(),
                    line(m.read.span().start),
                    line(m.binder.span().start),
                )
            })
            .collect();
        let want: Vec<(String, usize, usize)> = [
            ("a", 1, 1),
            ("a", 2, 1),
            ("x", 3, 3),
            ("a", 3, 2),
            ("b", 3, 1),
            ("xs", 4, 3),
            ("y", 5, 4),
            ("a", 8, 2),
            ("n", 9, 9),
            ("n", 9, 9),
        ]
        .map(|(n, r, b)| (n.to_owned(), r, b))
        .into();
        assert_eq!(got, want);
    }
}
