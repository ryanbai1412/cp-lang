//! Contract 7's engine code: what `exec` assumes of a compiled `Code`, checked before every run,
//! so a lowering or peephole slip is a named internal fault and never a wrong answer. Each
//! block runs in the frame of the fn whose body or region body it is: every register an op
//! names lies in that frame, every jump lands in the block, a row reads the widths `ops` gives
//! its op, a trapping op in a block with an origin table has one origin, and a `Restore` reads
//! a save some `Enter` wrote on every way to it.
use crate::compile::{ArgCode, Code, Leave, Op, Reg, Root, Step, LEAVE};
use crate::peep;
use cpl_ir::ops;

/// The first broken assumption, as a fault's text.
pub(crate) fn code(c: &Code) -> Result<(), &'static str> {
    let owners = owners(c).map_err(leak)?;
    for (b, own) in owners.iter().enumerate() {
        if let Some((frame, body)) = *own {
            block(c, b, frame, body).map_err(|e| leak(format!("engine code, block {b}: {e}")))?;
        }
    }
    Ok(())
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Each block's frame size and whether it is a region body; `None` for a block nothing runs.
fn owners(c: &Code) -> Result<Vec<Option<(u32, bool)>>, String> {
    let mut own: Vec<Option<(u32, bool)>> = vec![None; c.blocks.len()];
    let mut work: Vec<(u32, u32, bool)> = Vec::new();
    for (f, fc) in c.funcs.iter().enumerate() {
        if fc.block as usize >= c.blocks.len() {
            return Err(format!(
                "engine code: fn {f}'s body is block {}, past the blocks",
                fc.block
            ));
        }
        work.push((fc.block, fc.frame, false));
    }
    while let Some((b, frame, body)) = work.pop() {
        match own[b as usize] {
            Some(o) if o == (frame, body) => continue,
            Some(o) => {
                return Err(format!(
                    "engine code: block {b} runs as {o:?} and as {:?}",
                    (frame, body)
                ));
            }
            None => own[b as usize] = Some((frame, body)),
        }
        for op in &c.blocks[b as usize] {
            if let Op::Region { body: rb, .. } = *op {
                if rb as usize >= c.blocks.len() {
                    return Err(format!(
                        "engine code: block {b} runs region body {rb}, past the blocks"
                    ));
                }
                work.push((rb, frame, true));
            }
        }
    }
    Ok(own)
}

fn block(c: &Code, b: usize, frame: u32, body: bool) -> Result<(), String> {
    let ops = &c.blocks[b];
    let n = ops.len() as u32;
    let fits = |r: Reg, w: u32| u64::from(r) + u64::from(w) <= u64::from(frame);
    let regs = |i: usize, ws: &[(Reg, u32)]| match ws.iter().find(|&&(r, w)| !fits(r, w)) {
        Some(&(r, w)) => Err(format!(
            "op {i} {:?} names words {r}..{} past its frame of {frame}",
            ops[i],
            r + w
        )),
        None => Ok(()),
    };
    let place = |i: usize, p: u32| -> Result<(), String> {
        let Some(pc) = c.places.get(p as usize) else {
            return Err(format!(
                "op {i} {:?} names place {p}, past the places",
                ops[i]
            ));
        };
        let mut ws = Vec::new();
        if let Root::Local(r) = pc.root {
            ws.push((r, 1));
        }
        ws.extend(pc.steps.iter().filter_map(|s| match *s {
            Step::Slot { i, .. } => Some((i, 1)),
            _ => None,
        }));
        regs(i, &ws)
    };
    let lay = |i: usize, l: u32| match (l as usize) < c.lays.size.len() {
        true => Ok(()),
        false => Err(format!(
            "op {i} {:?} names layout {l}, past the layouts",
            ops[i]
        )),
    };
    let to = |i: usize, t: u32| match t <= n {
        true => Ok(()),
        false => Err(format!(
            "op {i} {:?} jumps to {t}, past the block's {n} ops",
            ops[i]
        )),
    };
    let call = |i: usize, k: u32| -> Result<(), String> {
        let Some(cc) = c.calls.get(k as usize) else {
            return Err(format!(
                "op {i} {:?} names call {k}, past the calls",
                ops[i]
            ));
        };
        let Some(fc) = c.funcs.get(cc.f as usize) else {
            return Err(format!(
                "op {i} {:?} calls fn {}, past the fns",
                ops[i], cc.f
            ));
        };
        regs(i, &[(cc.d, fc.ret)])?;
        for a in &cc.args {
            match *a {
                ArgCode::Move { s, n } => regs(i, &[(s, n)])?,
                ArgCode::Lend { p } => place(i, p)?,
            }
        }
        Ok(())
    };
    let within = |i: usize, k: usize, len: usize, what: &str| match k < len {
        true => Ok(()),
        false => Err(format!(
            "op {i} {:?} names {what} {k}, past the {len} there are",
            ops[i]
        )),
    };
    for (i, op) in ops.iter().enumerate() {
        let mut o = *op;
        if let Some(&mut p) = peep::place_of(&mut o) {
            place(i, p)?;
        }
        match *op {
            Op::Load { lay: l, .. }
            | Op::Drop { lay: l, .. }
            | Op::Yield { lay: l, .. }
            | Op::Retain { lay: l, .. }
            | Op::RawEmpty { elem: l, .. }
            | Op::RawNew { elem: l, .. }
            | Op::RawGet { elem: l, .. }
            | Op::RawSet { elem: l, .. }
            | Op::RawTake { elem: l, .. }
            | Op::RawCap { elem: l, .. } => lay(i, l)?,
            Op::LendOut { p, lay: l, .. } => {
                place(i, p)?;
                lay(i, l)?;
            }
            _ => {}
        }
        match *op {
            Op::Text { t, .. } => within(i, t as usize, c.texts.len(), "text")?,
            Op::Check { msg, .. } => within(i, msg as usize, c.msgs.len(), "message")?,
            Op::Event { e } => within(i, e as usize, c.events.len(), "EventCode")?,
            Op::Switch { table, .. } => within(i, table as usize, c.tables.len(), "table")?,
            Op::Call { c: k } => call(i, k)?,
            Op::Region { c: k, var, .. } => {
                call(i, k)?;
                regs(i, &[(var, 1)])?;
            }
            Op::Yield { s, lay: l, .. } => regs(i, &[(s, c.lays.size[l as usize])])?,
            Op::Showing { d, .. } => regs(i, &[(d, 1)])?,
            Op::Leave(Leave::Break | Leave::Continue) if !body => {
                return Err(format!(
                    "op {i} {op:?} leaves a loop from a fn body, which no region runs"
                ));
            }
            Op::Row { op: r, k, .. } => row(r, k).map_err(|e| format!("op {i} {op:?}: {e}"))?,
            Op::CmpJump { op: r, o, .. } => {
                row(r, ops::Kernel::Cmp(o)).map_err(|e| format!("op {i} {op:?}: {e}"))?
            }
            _ => {}
        }
        if let Some((reads, writes)) = peep::effect(op, &c.places, &c.lays) {
            regs(i, &reads)?;
            regs(i, &writes)?;
        }
        match *op {
            Op::Region { jumps, .. } => {
                for t in [jumps.brk, jumps.cont, jumps.other]
                    .into_iter()
                    .filter(|&t| t != LEAVE)
                {
                    to(i, t)?;
                }
            }
            _ => {
                for t in peep::targets(op, &c.tables) {
                    to(i, t)?;
                }
            }
        }
    }
    origins(c, b)?;
    restores(c, b)
}

/// A row's kernel is the one `ops::kernel` chooses for its op: the widths `ops` reads and writes.
fn row(op: cpl_ty::intr::Intr, k: ops::Kernel) -> Result<(), String> {
    if !ops::on_scalars(op) {
        return Err("a row of an op that is not on scalars".into());
    }
    let ok = match k {
        ops::Kernel::Unary(s) => s == ops::sig(op, s.arg),
        ops::Kernel::Cmp(_) | ops::Kernel::WideCmp => ops::compares(op),
        ops::Kernel::Int | ops::Kernel::Word | ops::Kernel::Float | ops::Kernel::Wide { .. } => {
            !ops::compares(op)
        }
    };
    match ok {
        true => Ok(()),
        false => Err(format!("kernel {k:?} is not the one ops gives {op:?}")),
    }
}

/// A block's origin table has an origin for each op, one that a trap can report at a trapping
/// op, and its chain marks name chains that exist, in order.
fn origins(c: &Code, b: usize) -> Result<(), String> {
    let ops = &c.blocks[b];
    let marks = c.marks.get(b).map_or(&[][..], Vec::as_slice);
    if marks.windows(2).any(|w| w[0].0 > w[1].0)
        || marks
            .iter()
            .any(|&(at, ch)| at as usize > ops.len() || ch as usize >= c.chains.len())
    {
        return Err(format!(
            "chain marks {marks:?} out of order or past its ops"
        ));
    }
    let table = c.origins.get(b).map_or(&[][..], Vec::as_slice);
    if table.is_empty() {
        return Ok(());
    }
    if table.len() != ops.len() {
        return Err(format!("{} origins for {} ops", table.len(), ops.len()));
    }
    for (i, (op, &(origin, s))) in ops.iter().zip(table).enumerate() {
        if s as usize >= c.saved.len() {
            return Err(format!(
                "op {i} {op:?} names call origins {s}, past the saved"
            ));
        }
        if origin == peep::MIXED && peep::traps(op, &c.places) {
            return Err(format!(
                "op {i} {op:?} may trap where the ways to it set different origins"
            ));
        }
    }
    Ok(())
}

/// Every way to a `Restore` writes its save first: an `Enter`, or the chain register a block
/// outside set.
fn restores(c: &Code, b: usize) -> Result<(), String> {
    let ops = &c.blocks[b];
    let mut need: Vec<Reg> = (ops.iter())
        .filter_map(|op| match *op {
            Op::Restore { save } => Some(save),
            _ => None,
        })
        .collect();
    if need.is_empty() {
        return Ok(());
    }
    need.sort_unstable();
    need.dedup();
    let first = c.marks.get(b).and_then(|m| m.first()).map_or(0, |m| m.1);
    let mut start: Vec<Reg> = (c.chains[first as usize].iter())
        .map(|&(_, save)| save)
        .filter(|r| need.contains(r))
        .collect();
    start.sort_unstable();
    start.dedup();
    let mut before: Vec<Option<Vec<Reg>>> = vec![None; ops.len()];
    let mut work = Vec::new();
    if !ops.is_empty() {
        before[0] = Some(start);
        work.push(0usize);
    }
    while let Some(i) = work.pop() {
        let Some(mut set) = before[i].clone() else {
            continue;
        };
        let op = &ops[i];
        if matches!(*op, Op::Restore { save } if set.binary_search(&save).is_err()) {
            return Err(format!(
                "op {i} {op:?} restores a save no Enter wrote on some way to it"
            ));
        }
        let writes = match *op {
            Op::Enter { save, .. } => vec![(save, 1)],
            _ => peep::effect(op, &c.places, &c.lays).map_or(Vec::new(), |e| e.1),
        };
        for &r in &need {
            if writes.iter().any(|&(a, w)| a <= r && r < a + w) {
                if let Err(at) = set.binary_search(&r) {
                    set.insert(at, r);
                }
            }
        }
        let mut next = peep::targets(op, &c.tables);
        if !matches!(*op, Op::Jump { .. } | Op::Leave(_) | Op::Fail { .. }) {
            next.push(i as u32 + 1);
        }
        for t in next
            .into_iter()
            .map(|t| t as usize)
            .filter(|&t| t < ops.len())
        {
            let joined = match &before[t] {
                None => set.clone(),
                Some(o) => o.iter().copied().filter(|r| set.contains(r)).collect(),
            };
            if before[t].as_ref() != Some(&joined) {
                before[t] = Some(joined);
                work.push(t);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compile::FnCode;

    /// One fn of a 4-word frame whose body is `ops`, with an origin table.
    fn one(ops: Vec<Op>) -> Code {
        let n = ops.len();
        Code {
            blocks: vec![ops],
            funcs: vec![FnCode {
                frame: 4,
                ..FnCode::default()
            }],
            origins: vec![vec![(1, 0); n]],
            marks: vec![vec![(0, 0)]],
            chains: vec![vec![]],
            saved: vec![vec![]],
            ..Code::default()
        }
    }

    #[test]
    fn engine_code_breaking_an_assumption_is_refused() {
        assert_eq!(
            code(&one(vec![Op::Imm { d: 3, v: 1 }, Op::Jump { t: 2 }])),
            Ok(())
        );
        let broken = [
            ("past its frame", vec![Op::Imm { d: 4, v: 1 }]),
            ("past the block", vec![Op::Jump { t: 2 }]),
            ("leaves a loop", vec![Op::Leave(Leave::Break)]),
            ("no Enter wrote", vec![Op::Restore { save: 0 }]),
            (
                "names message",
                vec![Op::Check {
                    c: 0,
                    kind: cpl_ty::intr::CheckKind::Assert,
                    origin: 1,
                    msg: 0,
                }],
            ),
        ];
        for (why, ops) in broken {
            let e = code(&one(ops)).expect_err(why);
            assert!(e.contains(why), "{why}: {e}");
        }
        let mut c = one(vec![
            Op::Enter { origin: 1, save: 0 },
            Op::Restore { save: 0 },
        ]);
        assert_eq!(code(&c), Ok(()));
        c.blocks[0].insert(0, Op::JumpUnless { c: 1, t: 2 });
        c.origins[0].push((1, 0));
        assert!(code(&c).is_err(), "a way around the Enter");
        let mut c = one(vec![Op::Imm { d: 0, v: 1 }]);
        c.origins[0].clear();
        c.origins[0].extend([(1, 0), (1, 0)]);
        assert!(code(&c).is_err(), "an origin table longer than its ops");
    }
}
