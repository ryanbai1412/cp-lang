//! Continuations for deep direct calls. Keep the same frame table, argument
//! transfers, step counter and statement evaluator as the recursive walk.
use super::*;

type Block<'a> = &'a [Stmt<CTy>];

struct Caller<'a> {
    result: usize,
    args: &'a [Arg<CTy>],
    here: u32,
    logged: bool,
    callee: usize,
    branches: usize,
    rest: Block<'a>,
}

impl<'a> Machine<'a> {
    pub(super) fn deep_block(&mut self) -> R<Flow> {
        let mut callers = Vec::new();
        let result = self.resume(&mut callers);
        // A trap retains frames for its backtrace, but ends every log scope.
        for caller in callers.iter().rev() {
            if caller.logged {
                self.calls.leave(caller.callee);
            }
        }
        result
    }

    fn resume(&mut self, callers: &mut Vec<Caller<'a>>) -> R<Flow> {
        let mut branches = Vec::new();
        let mut block = self.funcs[self.frames[self.cur].f].body.as_slice();
        loop {
            let mut flow = Flow::Normal;
            while let Some((stmt, rest)) = block.split_first() {
                block = rest;
                if let Stmt::If(test, yes, no) = stmt {
                    let V::Bool(take) = self.expr(test, self.cur)? else {
                        return broken("if on a non-Bool");
                    };
                    if !rest.is_empty() {
                        branches.push(rest);
                    }
                    block = if take { yes } else { no };
                    continue;
                }
                if let Stmt::Let(
                    result,
                    Expr {
                        kind: EK::Call(Target::Inst(f), args, site),
                        ..
                    },
                ) = stmt
                {
                    let here = self.enter(*site);
                    let values = self.pass(args, self.cur)?;
                    let logged = self.live();
                    if logged {
                        self.calls.enter(*f, self.frames.len());
                    }
                    callers.push(Caller {
                        callee: *f,
                        result: *result,
                        args,
                        here,
                        logged,
                        branches: branches.len(),
                        rest,
                    });
                    self.push_frame(*f, values, None)?;
                    block = &self.funcs[*f].body;
                    continue;
                }
                flow = self.block(std::slice::from_ref(stmt), self.cur)?;
                if !matches!(flow, Flow::Normal) {
                    break;
                }
            }
            let base = callers.last().map_or(0, |c| c.branches);
            if matches!(flow, Flow::Normal) && branches.len() > base {
                block = branches.pop().unwrap();
                continue;
            }
            let Some(caller) = callers.pop() else {
                return Ok(flow);
            };
            branches.truncate(base);
            if caller.logged {
                self.calls.leave(self.frames[self.cur].f);
            }
            let (value, back, _) = self.pop_frame(flow)?;
            self.hand_back(caller.args, self.cur, back)?;
            self.at = caller.here;
            self.frames[self.cur].locals[caller.result] = value;
            block = caller.rest;
        }
    }
}
