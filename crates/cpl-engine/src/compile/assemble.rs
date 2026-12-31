//! Append an instance's local pools to the program. Jumps are block-local; only
//! references to other blocks or pools need rebasing.
use super::*;

pub(crate) fn compile(p: &Program, funcs: &[Func<CTy>]) -> Code {
    let mut c = Code {
        chains: vec![Vec::new()],
        saved: vec![Vec::new()],
        main: p.main as u32,
        ..Code::default()
    };
    c.char_lay = c.lays.of(p, &CTy::Char);
    let mut global_at = Vec::with_capacity(p.globals.len());
    for g in &p.globals {
        global_at.push(c.globals);
        let l = c.lays.of(p, g);
        c.globals += c.lays.size[l as usize];
        c.global_lays.push(l);
    }
    c.global_at = global_at.clone();
    c.stack = Stack::new(p, Limits::default());
    for i in 0..funcs.len() {
        let part = emit(p, funcs, i, &global_at, &c.stack);
        c.append(p, part);
    }
    crate::peep::tidy(&mut c);
    c
}

pub(super) fn frame(lays: &mut Layouts, p: &Program, f: &Func<CTy>) -> (FnCode, Vec<Reg>) {
    let ret = lays.of(p, &f.ret);
    let mut at = lays.size[ret as usize];
    let mut off = Vec::with_capacity(f.locals.len());
    for t in &f.locals {
        off.push(at);
        let l = lays.of(p, t);
        at += lays.size[l as usize];
    }
    let mut drops = Vec::with_capacity(f.drops.len());
    for &l in &f.drops {
        drops.push((off[l], lays.of(p, &f.locals[l])));
    }
    let frame = FnCode {
        block: 0,
        frame: at,
        ret: lays.size[ret as usize],
        params: f
            .params
            .iter()
            .map(|(l, _)| {
                let lay = lays.of(p, &f.locals[*l]);
                (off[*l], lays.size[lay as usize])
            })
            .collect(),
        lent: f.params.iter().map(|(_, m)| m.lent()).collect(),
        locals: at,
        drops,
    };
    (frame, off)
}

/// One function and its region blocks, with all pool references in local numbers.
#[derive(Default, Clone)]
pub struct Piece {
    pub(super) chains: Vec<Vec<(u32, Reg)>>,
    pub(super) marks: Vec<Vec<(u32, u32)>>,
    pub(super) blocks: Vec<Vec<Op>>,
    pub(super) frame: FnCode,
    pub(super) places: Vec<PlaceCode>,
    pub(super) calls: Vec<CallCode>,
    pub(super) texts: Vec<String>,
    pub(super) msgs: Vec<String>,
    pub(super) events: Vec<EventCode>,
    pub(super) tables: Vec<Vec<u32>>,
    pub(super) lays: Layouts,
}

fn emit(p: &Program, funcs: &[Func<CTy>], i: usize, global_at: &[u32], stack: &Stack) -> Piece {
    let mut c = Piece {
        chains: vec![Vec::new()],
        ..Piece::default()
    };
    let f = &funcs[i];
    let (mut fc_frame, off) = frame(&mut c.lays, p, f);
    let frame = fc_frame.frame;
    let k = if loops(&f.body) { CONSTS } else { 0 };
    let mut fc = Fc {
        c: &mut c,
        p,
        f,
        funcs,
        stack,
        off,
        global_at,
        top: frame + k,
        max: frame + k,
        ops: (0..k).map(|j| Op::Imm { d: frame + j, v: 0 }).collect(),
        loops: Vec::new(),
        ret: 0,
        exits: None,
        inlining: vec![i],
        inlined: 0,
        chain: 0,
        marks: vec![(0, 0)],
        lending: None,
        looping: 0,
        consts: Vec::new(),
        kregs: (frame, k),
    };
    fc.block(&f.body);
    // Each constant a loop asked for set at entry; the rest of the first ops become jumps
    // to the next op, which `tidy` drops.
    for j in 0..k as usize {
        fc.ops[j] = match fc.consts.get(j) {
            Some(&v) => Op::Imm {
                d: frame + j as u32,
                v,
            },
            None => Op::Jump { t: j as u32 + 1 },
        };
    }
    let (ops, max) = (std::mem::take(&mut fc.ops), fc.max);
    let marks = std::mem::take(&mut fc.marks);
    fc_frame.frame = max;
    fc_frame.block = c.blocks.len() as u32;
    c.blocks.push(ops);
    c.marks.push(marks);
    c.frame = fc_frame;
    c
}

struct Bases {
    block: u32,
    place: u32,
    call: u32,
    text: u32,
    msg: u32,
    event: u32,
    table: u32,
    lays: Vec<Lay>,
}

impl Bases {
    fn op(&self, op: &mut Op) {
        match op {
            Op::Region { c, body, .. } => {
                *c += self.call;
                *body += self.block;
            }
            Op::Call { c } => *c += self.call,
            Op::Peek { p, .. } | Op::Take { p, .. } | Op::Put { p, .. } => *p += self.place,
            Op::Load { p, lay, .. }
            | Op::LendOut { p, lay, .. }
            | Op::RawSet { p, elem: lay, .. }
            | Op::RawTake { p, elem: lay, .. } => {
                *p += self.place;
                *lay = self.lays[*lay as usize];
            }
            Op::Drop { lay, .. }
            | Op::Yield { lay, .. }
            | Op::Retain { lay, .. }
            | Op::RawEmpty { elem: lay, .. }
            | Op::RawNew { elem: lay, .. }
            | Op::RawGet { elem: lay, .. }
            | Op::RawCap { elem: lay, .. } => {
                *lay = self.lays[*lay as usize];
            }
            Op::Text { t, .. } => *t += self.text,
            Op::Switch { table, .. } => *table += self.table,
            Op::Check { msg, .. } => *msg += self.msg,
            Op::Event { e } => *e += self.event,
            Op::Imm { .. }
            | Op::Addr { .. }
            | Op::Move { .. }
            | Op::Row { .. }
            | Op::At { .. }
            | Op::Fits { .. }
            | Op::Enter { .. }
            | Op::Jump { .. }
            | Op::JumpUnless { .. }
            | Op::CmpJump { .. }
            | Op::JumpIf { .. }
            | Op::Leave(_)
            | Op::Machine { .. }
            | Op::Out { .. }
            | Op::AssertFail { .. }
            | Op::ParseF64 { .. }
            | Op::Showing { .. }
            | Op::Capture
            | Op::Fail { .. }
            | Op::GetG { .. }
            | Op::PutG { .. }
            | Op::Zero { .. }
            | Op::Restore { .. } => {}
        }
    }
}

impl Code {
    pub(super) fn append(&mut self, p: &Program, mut part: Piece) {
        let bases = Bases {
            block: self.blocks.len() as u32,
            place: self.places.len() as u32,
            call: self.calls.len() as u32,
            text: self.texts.len() as u32,
            msg: self.msgs.len() as u32,
            event: self.events.len() as u32,
            table: self.tables.len() as u32,
            lays: self.lays.include(p, &part.lays),
        };
        for op in part.blocks.iter_mut().flatten() {
            bases.op(op);
        }
        {
            let f = &mut part.frame;
            f.block += bases.block;
            for (_, l) in &mut f.drops {
                *l = bases.lays[*l as usize];
            }
        }
        for call in &mut part.calls {
            for arg in &mut call.args {
                if let ArgCode::Lend { p } = arg {
                    *p += bases.place;
                }
            }
        }
        for (_, chain) in part.marks.iter_mut().flatten() {
            if *chain != 0 {
                *chain += self.chains.len() as u32 - 1;
            }
        }
        self.chains.extend(part.chains.into_iter().skip(1));
        self.marks.extend(part.marks);
        self.blocks.extend(part.blocks);
        self.funcs.push(part.frame);
        self.places.extend(part.places);
        self.calls.extend(part.calls);
        self.texts.extend(part.texts);
        self.msgs.extend(part.msgs);
        self.events.extend(part.events);
        self.tables.extend(part.tables);
    }
}
