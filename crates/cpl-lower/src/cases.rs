//! A file of test cases: the loop that runs them, and the case fn each runs.
use super::*;

impl Lw<'_> {
    pub(super) fn cases(&mut self, count: Option<&TExpr>, body: &[TStmt], out: &mut Vec<Stmt<Ty>>) {
        let mk = |kind, ty| Expr { site: 0, kind, ty };
        let call = Stmt::Expr(mk(EK::Call(Target::Case, vec![], 0), Ty::Unit));
        match count {
            // The count is read once; the cases left are counted down.
            Some(c) => {
                let c = self.expr(c, out);
                let left = self.temp(Ty::Int);
                out.push(Stmt::Let(left, c));
                let read = || mk(EK::Copy(Place::Local(left)), Ty::Int);
                let int = |i| mk(EK::Int(i), Ty::Int);
                let more = mk(
                    EK::Intr(Intr::Lt, vec![Arg::Value(int(0)), Arg::Value(read())], 0),
                    Ty::Bool,
                );
                // Cannot overflow: `left` is above 0.
                let step = mk(
                    EK::Intr(Intr::Sub, vec![Arg::Value(read()), Arg::Value(int(1))], 0),
                    Ty::Int,
                );
                out.push(Stmt::Loop(
                    vec![Stmt::If(more, vec![], vec![Stmt::Break]), call],
                    vec![Stmt::Assign(Place::Local(left), step)],
                    0,
                ));
            }
            None => {
                let more = mk(EK::Intr(Intr::InputLeft, vec![], 0), Ty::Bool);
                out.push(Stmt::Loop(
                    vec![Stmt::If(more, vec![], vec![Stmt::Break]), call],
                    vec![],
                    0,
                ));
            }
        }
        let (b, done) = self.scoped(|lw| {
            lw.scope.maker = FuncKey::Case;
            lw.nested(Frame::new(Ty::Unit), |lw| {
                let mut b = Vec::new();
                body.iter().for_each(|s| lw.stmt(s, &mut b));
                b
            })
        });
        self.out.case = Some(done.into_func(
            &self.body,
            self.rows,
            Head {
                key: FuncKey::Case,
                name: "case".into(),
                params: Vec::new(),
                n_captures: 0,
                body: b,
                ret: Ty::Unit,
                region: None,
                line: 0,
                maker: None,
                shown: "case".into(),
                guards: Vec::new(),
                owned_result: false,
                moving: false,
                fast: None,
                named: Named::Unnamed,
            },
        ));
    }
}
