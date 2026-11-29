//! The C++'s host stack, from the frames it emits (decision 747): a fn on a call cycle is
//! `noinline`, so its host frame is the words its values take, what the x86-64 SysV ABI keeps
//! a call, and the frames of the callees g++ may inline into it, counted at every level. A
//! callee whose frame would push the -O2 host stack past `HOST_ADDRESS` is `noinline` too,
//! largest frame first, and is on the stack once. Every other frame is on the stack at most
//! once, below the cycle or above it.
use cpl_next_ir::ir::*;
use cpl_next_ir::layout::Layouts;
use cpl_next_ir::prog::{CTy, Program};
use cpl_next_ir::run::{Limits, HOST_ADDRESS};

/// What one call keeps past its values under the SysV ABI: the return address, the six
/// callee-saved registers and the frame's 16-byte alignment.
pub const ABI_CALL_BYTES: u64 = 64;
/// ASan lays a frame's tracked values out in 32-byte granules, a redzone after each and a
/// header before them.
const ASAN_GRANULE: u64 = 32;

pub struct Host {
    /// Each fn that can reach itself.
    pub cyclic: Vec<bool>,
    /// Each fn g++ must not inline: the cyclic ones, and the callees counting at every level
    /// would not fit.
    pub noinline: Vec<bool>,
    /// Each fn's host frame at most, with the callees g++ may inline into it: -O2, then ASan.
    pub bound: Vec<[u64; 2]>,
    /// The most host bytes a cyclic fn takes per byte its call counts, rounded up: -O2, ASan.
    pub per: [u64; 2],
    /// The frames off every cycle, each on the stack at most once: -O2, ASan.
    pub top: [u64; 2],
}

pub fn host(p: &Program, funcs: &[Func<CTy>], limits: &Limits) -> Host {
    let mut lays = Layouts::default();
    let mut graph = Vec::new();
    let mut own = Vec::new();
    for f in funcs {
        let (mut calls, mut words) = (Vec::new(), Vec::new());
        let mut word = |t: &CTy| {
            let l = lays.of(p, t);
            u64::from(lays.size[l as usize])
        };
        words.extend(f.locals.iter().chain([&f.ret]).map(&mut word));
        block(&f.body, &mut |e| {
            match &e.kind {
                EK::Call(Target::Inst(j), ..) => calls.push(*j),
                _ => {}
            }
            words.push(word(&e.ty));
        });
        let o2 = 8 * words.iter().sum::<u64>() + ABI_CALL_BYTES;
        let asan = ASAN_GRANULE
            + (words.iter())
                .map(|w| (8 * w).div_ceil(ASAN_GRANULE) * ASAN_GRANULE + ASAN_GRANULE)
                .sum::<u64>()
            + ABI_CALL_BYTES;
        calls.extend(regions(&f.body));
        calls.sort_unstable();
        calls.dedup();
        graph.push(calls);
        own.push([o2, asan]);
    }
    let reach = |i: usize| {
        let (mut seen, mut todo) = (vec![false; funcs.len()], graph[i].clone());
        while let Some(j) = todo.pop() {
            if !std::mem::replace(&mut seen[j], true) {
                todo.extend(&graph[j]);
            }
        }
        seen
    };
    let reached: Vec<Vec<bool>> = (0..funcs.len()).map(reach).collect();
    let n = funcs.len();
    let cyclic: Vec<bool> = (0..n).map(|i| reached[i][i]).collect();
    let call_bytes: Vec<u64> = (funcs.iter()).map(|f| 8 * lays.call_words(p, f)).collect();
    // A callee g++ may inline lands in its caller's frame: it and those it reaches through
    // inlinable calls count in full, as though none shared a slot.
    let sizes = |noinline: &[bool]| {
        let inlined = |i: usize| {
            let (mut seen, mut todo) = (vec![false; n], graph[i].clone());
            while let Some(j) = todo.pop() {
                if !noinline[j] && !std::mem::replace(&mut seen[j], true) {
                    todo.extend(&graph[j]);
                }
            }
            seen
        };
        let inlined: Vec<Vec<bool>> = (0..n).map(inlined).collect();
        let bound: Vec<[u64; 2]> = (0..n)
            .map(|i| {
                [0, 1].map(|k| {
                    own[i][k]
                        + (0..n)
                            .filter(|&j| inlined[i][j])
                            .map(|j| own[j][k])
                            .sum::<u64>()
                })
            })
            .collect();
        let mut per = [1, 1];
        for i in (0..n).filter(|&i| cyclic[i]) {
            for k in 0..2 {
                per[k] = per[k].max(bound[i][k].div_ceil(call_bytes[i]));
            }
        }
        let top = [0, 1].map(|k| (0..n).filter(|&j| !cyclic[j]).map(|j| bound[j][k]).sum());
        (inlined, bound, per, top)
    };
    let mut noinline = cyclic.clone();
    loop {
        let (inlined, bound, per, top) = sizes(&noinline);
        let fits = limits.host_stack(per[0], top[0]) <= HOST_ADDRESS.saturating_sub(limits.memory);
        let at_every_level = (0..n).filter(|&j| (0..n).any(|i| cyclic[i] && inlined[i][j]));
        match at_every_level.max_by_key(|&j| (own[j][0], std::cmp::Reverse(j))) {
            Some(j) if !fits => noinline[j] = true,
            _ => {
                return Host {
                    cyclic,
                    noinline,
                    bound,
                    per,
                    top,
                }
            }
        }
    }
}

fn regions(b: &[Stmt<CTy>]) -> Vec<usize> {
    let mut out = Vec::new();
    for s in b {
        match s {
            Stmt::Region { target, body, .. } => {
                if let Target::Inst(j) = target {
                    out.push(*j);
                }
                out.extend(regions(body));
            }
            Stmt::If(_, a, c) | Stmt::Loop(a, c, _) => {
                out.extend(regions(a));
                out.extend(regions(c));
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| out.extend(regions(a))),
            _ => {}
        }
    }
    out
}

/// Calls `f` on every expression of `b`, operands too.
fn block<'a>(b: &'a [Stmt<CTy>], f: &mut impl FnMut(&'a Expr<CTy>)) {
    for s in b {
        match s {
            Stmt::Let(_, e)
            | Stmt::Assign(_, e)
            | Stmt::Expr(e)
            | Stmt::Fact(e)
            | Stmt::Return(Some(e))
            | Stmt::Check { cond: e, .. }
            | Stmt::Yield(e) => expr(e, f),
            Stmt::If(e, a, c) => {
                expr(e, f);
                block(a, f);
                block(c, f);
            }
            Stmt::Switch(e, arms) => {
                expr(e, f);
                arms.iter().for_each(|a| block(a, f));
            }
            Stmt::Loop(a, c, _) => {
                block(a, f);
                block(c, f);
            }
            Stmt::Region {
                target, args, body, ..
            } => {
                if let Target::Value(c) = target {
                    expr(c, f);
                }
                args.iter().for_each(|a| arg(a, f));
                block(body, f);
            }
            Stmt::Event(ev) => ev.vals.iter().for_each(|v| expr(v, f)),
            _ => {}
        }
    }
}

fn arg<'a>(a: &'a Arg<CTy>, f: &mut impl FnMut(&'a Expr<CTy>)) {
    if let Arg::Value(e) = a {
        expr(e, f);
    }
}

fn expr<'a>(e: &'a Expr<CTy>, f: &mut impl FnMut(&'a Expr<CTy>)) {
    f(e);
    match &e.kind {
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => expr(x, f),
        EK::MakeStruct(xs) | EK::MakeClosure(xs) => xs.iter().for_each(|x| expr(x, f)),
        EK::Call(_, args, _) | EK::Intr(_, args, _) => args.iter().for_each(|a| arg(a, f)),
        EK::CallValue(c, args, _) => {
            expr(c, f);
            args.iter().for_each(|a| arg(a, f));
        }
        _ => {}
    }
}
