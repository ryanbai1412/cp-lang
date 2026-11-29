//! Contract 7: the C++ emitter. A printer over canonical IR: one C++ shape per
//! node kind, and no decision of its own.
use cpl_next_ir::ir::*;
use cpl_next_ir::layout::{Layouts, Shape};
use cpl_next_ir::ops;
use cpl_next_ir::prog::{CTy, Program};
use cpl_next_ir::run::{HostFailure, Limits};
use std::collections::{HashMap, HashSet};

/// Appends formatted text to a `String`.
macro_rules! put {
    ($s:expr, $($arg:tt)*) => {
        $s.push_str(&format!($($arg)*))
    };
}
/// `put!`, then a newline.
macro_rules! put_line {
    ($s:expr, $($arg:tt)*) => {{
        put!($s, $($arg)*);
        $s.push('\n');
    }};
}

/// GLUE: the host headers the runtime and the emitted program use.
const GLUE_INCLUDES: &str = r#"#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cerrno>
#include <pthread.h>
#include <csignal>
#include <cstring>
#include <unistd.h>
#include <new>
#include <vector>
#include <string>
"#;

/// GLUE: the trace buffer, where an event showing a value captures what is written instead of
/// stdout (`cpl_capture`), and the trap. Under ASan a trap is an ordinary call (`CPL_NORETURN`): ASan
/// clears the whole stack before a noreturn call and warns on stderr past 64 MB of it, as the
/// run's host stack is.
const GLUE_TRAP: &str = r#"// The innermost line of the user's file that is running (`ir::Site`).
static int cpl_at = 0; static std::string* cpl_capture = nullptr;
static char cpl_tb[1 << 16]; static size_t cpl_tn = 0;
static void cpl_tflush() { if (cpl_tn && write(2, cpl_tb, cpl_tn)) {} cpl_tn = 0; }
static void cpl_tput(const char* p, size_t n) { if (cpl_tn + n > sizeof cpl_tb) cpl_tflush(); if (n > sizeof cpl_tb) { if (write(2, p, n)) {} } else { memcpy(cpl_tb + cpl_tn, p, n); cpl_tn += n; } }
#ifdef __SANITIZE_ADDRESS__
#define CPL_NORETURN __attribute__((noipa, no_sanitize_address))
#else
#define CPL_NORETURN [[noreturn]]
#endif
CPL_NORETURN static void cpl_trap(const char* code, const char* msg) {
    fflush(stdout); cpl_tflush();
    fprintf(stderr, "trap: %s: line %d: %s\n", code, cpl_at, msg);
    exit(3);
}
"#;

/// GLUE: a fault's trap, the stack's count and its guard, after the trap table
/// `ops::cpp_trap_table` writes.
/// `cpl_segv` runs uninstrumented: ASan would warn that its `_exit` leaves from the signal stack.
/// Only `write` is safe in it: its line goes after the trace through the trace's buffer
/// (`cpl_tput`). A fault on the host stack the run got in full is a frame past its emitted bound
/// (exit 7, decision 747), named by the emitted fn starting nearest below the faulting
/// instruction; any other is the host stack running out (exit 6).
/// `cpl_sp` is the stack words the calls running take (`run::Stack`); a `cpl_frame` gives its
/// call's words back as it leaves.
const GLUE_STACK: &str = r#"CPL_NORETURN static void cpl_fail(int f) { cpl_trap(cpl_faults[f][0], cpl_faults[f][1]); }
static uint64_t cpl_sp = 0;
static int cpl_host_got = 0;
struct cpl_frame { uint64_t was; ~cpl_frame() { cpl_sp = was; } };
static char cpl_altstack[1 << 16];
static char* cpl_host_base = nullptr;
struct cpl_fn_at { uintptr_t at; const char* name; };
static const cpl_fn_at* cpl_fns_at = nullptr;
static int cpl_fns_n = 0;
__attribute__((no_sanitize_address)) static void cpl_segv(int, siginfo_t* si, void* uc) {
    const char* said[] = {CPL_HOST_OVERFLOW[cpl_host_got], "", ""};
    int code = CPL_HOST_OVERFLOW_EXIT;
    if (cpl_host_got == 0 && (uint64_t)(cpl_host_base - (char*)si->si_addr) < CPL_HOST_TRIES[0] + (1 << 20)) {
        uintptr_t ip = 0, best = 0;
#if defined(__x86_64__) && defined(REG_RIP)
        ip = (uintptr_t)((ucontext_t*)uc)->uc_mcontext.gregs[REG_RIP];
#endif
        said[0] = "internal error: the host frame of "; said[1] = "a fn cpl emitted";
        said[2] = " passed the bound cpl emitted for it\n";
        for (int i = 0; i < cpl_fns_n; i++)
            if (cpl_fns_at[i].at <= ip && cpl_fns_at[i].at > best) best = cpl_fns_at[i].at, said[1] = cpl_fns_at[i].name;
        code = CPL_HOST_BOUND_EXIT;
    }
    for (const char* l : said) cpl_tput(l, strlen(l));
    cpl_tflush();
    _exit(code);
}
#ifdef __SANITIZE_ADDRESS__
extern "C" const char* __asan_default_options() { return "handle_segv=0:handle_sigbus=0:use_sigaltstack=0"; }
#endif
static void cpl_guard_stack() {
    stack_t ss; ss.ss_sp = cpl_altstack; ss.ss_size = sizeof cpl_altstack; ss.ss_flags = 0;
    sigaltstack(&ss, nullptr);
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_sigaction = cpl_segv; sa.sa_flags = SA_ONSTACK | SA_SIGINFO;
    sigaction(SIGSEGV, &sa, nullptr); sigaction(SIGBUS, &sa, nullptr);
}
"#;

/// The runtime's storage and input, after the rows `ops::cpp_runtime` writes.
fn runtime(limits: &Limits, per: [u64; 2], top: [u64; 2]) -> String {
    let (table, rows, rand) = (ops::cpp_trap_table(), ops::cpp_runtime(), ops::cpp_rand());
    let refused = HostFailure::Refused;
    let host = |asan: bool| {
        let (tries, wanted) = (
            limits.host_tries(per[usize::from(asan)], top[usize::from(asan)]),
            limits.host_stack(per[usize::from(asan)], top[usize::from(asan)]),
        );
        let lines: Vec<String> = (tries.iter())
            .map(|&got| format!("{:?}", HostFailure::overflow_line(got, wanted) + "\n"))
            .collect();
        let sizes: Vec<String> = tries.iter().map(|n| format!("{n}ULL")).collect();
        format!(
            "static const int CPL_HOST_TRIED = {}; static const uint64_t CPL_HOST_PER = {}ULL; static const uint64_t CPL_HOST_TOP = {}ULL;\nstatic const uint64_t CPL_HOST_TRIES[] = {{{}}};\n\
             static const char* const CPL_HOST_OVERFLOW[] = {{{}}};\n",
            tries.len(),
            per[usize::from(asan)],
            top[usize::from(asan)],
            sizes.join(", "),
            lines.join(", ")
        )
    };
    let memory = format!(
        "static const int64_t CPL_MEMORY = {}LL;\nstatic const uint64_t CPL_STACK_ROOM = {}ULL;\n\
         #ifdef __SANITIZE_ADDRESS__\n{}#else\n{}#endif\n\
         static const char* const CPL_HOST_REFUSED = {:?}; static const int CPL_HOST_REFUSED_EXIT = {};\n\
         static const int CPL_HOST_OVERFLOW_EXIT = {}; static const int CPL_HOST_BOUND_EXIT = {};\n",
        limits.memory,
        limits.stack_words(),
        host(true),
        host(false),
        format!("{}: {} MB\n", refused.line(), limits.stack >> 20),
        refused.exit(),
        HostFailure::Overflow.exit(),
        cpl_next_ir::run::EXIT_HOST_BOUND
    );
    // `Unit` is laid out as nothing (`Shape::Zero`), as a struct with no parts is.
    let input = cpl_next_ir::ops::CPP_INPUT;
    let unit = no_parts("cpl_unit");
    // A Bool cell is a struct of its one Bool, as `std::vector<bool>` packs bits so its cells
    // could not be lent as `bool&`.
    let cell = with_parts(BOOL_CELL, &["bool f0;".to_string()]);
    format!(
        "{GLUE_INCLUDES}{unit}\n{cell}\n{GLUE_TRAP}{memory}{table}{rand}{GLUE_STACK}{rows}\
         {input}{GLUE_INPUT}{GLUE_THUNK}"
    )
}

/// A struct with no parts: one laid out as a word or nothing (`Shape::Zero`).
fn no_parts(n: &str) -> String {
    format!("struct {n} {{ }};")
}

/// A struct of `fs`, its parts in the layout table's order.
fn with_parts(n: &str, fs: &[String]) -> String {
    format!("struct {n} {{ {} }};", fs.join(" "))
}

/// The C++ type of a cell of Bool storage, and the part of it that is the Bool.
const BOOL_CELL: &str = "cpl_bool_cell";

/// GLUE: stdin, filled as the program asks for it.
const GLUE_INPUT: &str = r#"// Whether byte `j` past the read position of the input reads take (`ops::CPP_INPUT`) is in,
// reading its descriptor until it is; waiting for it hands over the output (R10.4).
static __attribute__((noinline)) bool cpl_fill(size_t j) {
    static char b[1 << 16];
    for (ssize_t n; !cpl_in->ended && cpl_in->at + j >= cpl_in->bytes.size();) {
        fflush(stdout);
        cpl_in->bytes.erase(0, cpl_in->at); cpl_in->at = 0;
        do n = read(cpl_in->fd, b, sizeof b); while (n < 0 && errno == EINTR);
        if (n > 0) cpl_in->bytes.append(b, (size_t)n); else cpl_in->ended = true;
    }
    return cpl_in->at + j < cpl_in->bytes.size();
}
// Given a file, a run reads the hidden test from it and its peer, the solution, on stdin (R06.4.3).
static void cpl_args(int argc, char** argv) { if (argc > 1) { FILE* f = fopen(argv[1], "rb"); cpl_inputs[0].fd = f ? fileno(f) : -1; cpl_inputs[0].peer = &cpl_inputs[1]; cpl_inputs[1].peer = cpl_inputs; } }
"#;

/// GLUE: a generator's thunk.
const GLUE_THUNK: &str = r#"// The caller's code handed to a generator or lender that calls itself: two words, not owning.
// Used only there; elsewhere the callee is a template and the code is inlined.
template <class T> struct cpl_body {
    void* env;
    int (*fn)(void*, T);
    template <class L> cpl_body(L& l) : env(&l), fn([](void* e, T x) -> int { return (*static_cast<L*>(e))(static_cast<T>(x)); }) {}
    int operator()(T x) const { return fn(env, static_cast<T>(x)); }
};
"#;

/// What `break`, `continue` and `return` mean at a point in the output.
#[derive(Clone, Copy)]
struct Ctx {
    /// The innermost thing a `break` leaves: a loop, or a region body (`true`: a lender's).
    inner: Inner,
    /// Inside a region body, which is a C++ lambda: `return` cannot leave the fn directly.
    in_lambda: bool,
    /// The fn being printed is a generator or a lender.
    fn_region: bool,
}
/// What a jump leaves: the innermost loop or region body, or the fn.
#[derive(Clone, Copy)]
enum Leave {
    Break,
    Continue,
    Return,
}
#[derive(Clone, Copy)]
enum Inner {
    None,
    Loop(usize),
    Region(bool),
}

struct Emit<'a> {
    p: &'a Program,
    funcs: &'a [Func<CTy>],
    /// Generators and lenders that can reach themselves.
    recursive: Vec<bool>,
    names: HashMap<CTy, String>,
    order: Vec<CTy>,
    /// The IR's layout table: field order, members and where the tag is.
    lays: Layouts,
    /// The bytes a cell of each storage type takes (`Layouts::cell_bytes`).
    cells: HashMap<CTy, i64>,
    /// The origins of the fn being printed (`Func::origins`).
    origins: std::cell::Cell<&'a [u32]>,
    /// The local types of the fn being printed (`Func::locals`).
    locals: std::cell::Cell<&'a [CTy]>,
    /// The line of the user's file each origin is on: origin `o`'s is `lines[o - 1]`.
    lines: &'a [u32],
}

/// A union's C++ body: the tag, then one member's payload in storage shared by all of them, as
/// the layout table lays it out. A union whose members can hold a handle (`owns`) copies,
/// moves and destroys the member its tag names.
fn tagged(n: &str, ms: &[String], owns: bool) -> String {
    if ms.is_empty() {
        return "int64_t tag;".to_string();
    }
    let each = |f: &dyn Fn(usize) -> String| {
        let cases: Vec<String> = (0..ms.len())
            .map(|i| format!("case {i}: {} break;", f(i)))
            .collect();
        format!("switch (tag) {{ {} }}", cases.join(" "))
    };
    let mut b = String::new();
    for (i, m) in ms.iter().enumerate() {
        put!(b, "using M{i} = {m}; ");
    }
    let vs: Vec<String> = (0..ms.len()).map(|i| format!("M{i} v{i};")).collect();
    put!(
        b,
        "int64_t tag; union {{ {} }}; {n}() : tag(0), v0() {{}}",
        vs.join(" ")
    );
    let clear = if owns { "u.clear(); " } else { "" };
    for i in 0..ms.len() {
        put!(b, " static {n} m{i}(const M{i}& x) {{ {n} u; {clear}u.tag = {i}; new (&u.v{i}) M{i}(x); return u; }}");
    }
    if owns {
        let copy = each(&|i| format!("new (&v{i}) M{i}(o.v{i});"));
        let take = each(&|i| format!("new (&v{i}) M{i}(static_cast<M{i}&&>(o.v{i}));"));
        put!(b, " {n}(const {n}& o) : tag(o.tag) {{ {copy} }}");
        put!(b, " {n}({n}&& o) noexcept : tag(o.tag) {{ {take} }}");
        put!(b, " {n}& operator=(const {n}& o) {{ if (this != &o) {{ clear(); tag = o.tag; {copy} }} return *this; }}");
        put!(b, " {n}& operator=({n}&& o) noexcept {{ if (this != &o) {{ clear(); tag = o.tag; {take} }} return *this; }}");
        put!(
            b,
            " ~{n}() {{ clear(); }} void clear() {{ {} }}",
            each(&|i| format!("v{i}.~M{i}();"))
        );
    }
    b
}

/// The program as C++. A trap prints the line of `lines` its origin is on.
pub fn emit(p: &Program, funcs: &[Func<CTy>], lines: &[u32], limits: &Limits) -> String {
    let mut e = Emit {
        p,
        funcs,
        recursive: recursive_regions(funcs),
        names: HashMap::new(),
        order: Vec::new(),
        lays: Layouts::default(),
        cells: HashMap::new(),
        origins: std::cell::Cell::new(&[]),
        locals: std::cell::Cell::new(&[]),
        lines,
    };
    for f in funcs {
        for t in &f.locals {
            e.name(t);
        }
        e.name(&f.ret);
        if let Some((_, t)) = &f.region {
            e.name(t);
        }
        e.name_built(&f.body);
    }
    for t in &p.globals {
        e.name(t);
    }
    e.order = e.by_value_order();
    let raws: Vec<CTy> = (e.names.keys())
        .filter(|t| matches!(t, CTy::Raw(_)))
        .cloned()
        .collect();
    for t in raws {
        if let CTy::Raw(elem) = &t {
            let l = e.lays.of(p, elem);
            let bytes = e.lays.cell_bytes(l);
            e.cells.insert(t, bytes);
        }
    }
    let host = host::host(p, funcs, limits);
    let mut s = runtime(limits, host.per, host.top);
    for t in &e.order {
        put_line!(s, "struct {};", e.names[t]);
    }
    // Fields and members in the order, and the tag where, the IR's layout table puts them.
    let mut lays = std::mem::take(&mut e.lays);
    for t in e.order.clone() {
        if !matches!(t, CTy::Struct(..) | CTy::Clo(_) | CTy::Fn(..)) {
            continue;
        }
        let n = e.names[&t].clone();
        let l = lays.of(p, &t) as usize;
        let part = |m: u32| e.names[&lays.ty[m as usize]].clone();
        match &lays.shape[l] {
            Shape::Union(ms) => {
                let ms: Vec<String> = ms.iter().map(|m| part(*m)).collect();
                put_line!(
                    s,
                    "struct {n} {{ {} }};",
                    tagged(&n, &ms, lays.flat[l].is_none())
                );
            }
            Shape::Struct(fs) => {
                let fs: Vec<String> = (fs.iter().enumerate())
                    .map(|(i, (_, f))| format!("{} f{i};", part(*f)))
                    .collect();
                put_line!(s, "{}", with_parts(&n, &fs));
            }
            // A struct, closure or fn value laid out as a word or nothing has no parts.
            Shape::Zero | Shape::Word | Shape::Handle => put_line!(s, "{}", no_parts(&n)),
        }
    }
    e.lays = lays;
    for (i, t) in p.globals.iter().enumerate() {
        put_line!(s, "static {} g{i}{{}};", e.names[t]);
    }
    let sig = |i: usize, f: &Func<CTy>| {
        let sig = e.sig(i, f);
        match host.noinline[i] {
            true => sig.replacen("static ", "static __attribute__((noinline)) ", 1),
            false => sig,
        }
    };
    for (i, f) in funcs.iter().enumerate() {
        put_line!(s, "{};", sig(i, f));
    }
    let stack = cpl_next_ir::run::Stack::new(p, *limits);
    // Decision 747: a frame past the bound emitted for it faults on the guard page of a host
    // stack the run got in full, and `cpl_segv` names the noinline fn at or below the fault.
    let named: Vec<String> = (funcs.iter().enumerate())
        .filter(|&(i, _)| host.noinline[i])
        .map(|(i, f)| format!("{{(uintptr_t)&f{i}, {:?}}}", f.name))
        .collect();
    if !named.is_empty() {
        put_line!(
            s,
            "static const cpl_fn_at cpl_fns_at_table[] = {{{}}};",
            named.join(", ")
        );
    }
    for (i, f) in funcs.iter().enumerate() {
        put_line!(s, "// {}", f.name);
        if host.cyclic[i] {
            let [o2, asan] = host.bound[i];
            put_line!(s, "// host frame bound: -O2 {o2} B, ASan {asan} B");
        }
        put_line!(s, "{} {{", sig(i, f));
        let words = stack.words(i);
        put_line!(s, "    cpl_frame cpl_fr{{cpl_sp}}; cpl_sp = cpl_stack_enter(cpl_sp, {words}ULL, CPL_STACK_ROOM);");
        for (l, t) in f.locals.iter().enumerate() {
            if !f.params.iter().any(|(p, _)| *p == l) {
                put_line!(s, "    {} l{l}{{}};", e.names[t]);
            }
        }
        let mut label = 0;
        let ctx = Ctx {
            inner: Inner::None,
            in_lambda: false,
            fn_region: f.region.is_some(),
        };
        if f.region.is_some() {
            put_line!(s, "    int cpl_code = 0;");
        } else {
            put_line!(s, "    {} cpl_ret{{}};", e.names[&f.ret]);
        }
        e.origins.set(&f.origins);
        e.locals.set(&f.locals);
        e.block(&f.body, 1, &mut s, &mut label, ctx);
        if f.region.is_some() {
            put_line!(s, "    return cpl_code;");
        } else if f.ret == CTy::Unit {
            put_line!(s, "    return cpl_unit{{}};");
        } else {
            put_line!(s, "    __builtin_unreachable();");
        }
        put_line!(s, "}}");
    }
    // Spec 9.6: the run's `Limits::stack` runs out as `run::Stack` counts it. `main` runs on a
    // thread with `Limits::host_stack` of host stack, so the count, not the host, says when; a
    // machine that will not give it, or a run that outgrows it anyway, is a `HostFailure`.
    let base = stack.base();
    let fns = match named.len() {
        0 => String::new(),
        n => format!(" cpl_fns_at = cpl_fns_at_table; cpl_fns_n = {n};"),
    };
    put_line!(s, "static void* cpl_main(void*) {{ cpl_guard_stack(); cpl_host_base = (char*)__builtin_frame_address(0);{fns} cpl_sp = {base}ULL; f{}(); fflush(stdout); cpl_tflush(); return nullptr; }}", p.main);
    put_line!(
        s,
        "int main(int argc, char** argv) {{ pthread_attr_t a; pthread_t t; pthread_attr_init(&a);\n    cpl_args(argc, argv);\n    for (; cpl_host_got < CPL_HOST_TRIED; cpl_host_got++) {{\n        pthread_attr_setstacksize(&a, (size_t)CPL_HOST_TRIES[cpl_host_got]);\n        if (!pthread_create(&t, &a, cpl_main, nullptr)) {{ pthread_join(t, nullptr); return 0; }}\n    }}\n    fputs(CPL_HOST_REFUSED, stderr); return CPL_HOST_REFUSED_EXIT; }}"
    );
    s
}

impl Emit<'_> {
    fn line(&self, site: Site) -> u32 {
        match self.origins.get()[site as usize] {
            0 => 0,
            o => self.lines[o as usize - 1],
        }
    }
    /// The line of the first operation in `e` that can trap, or 0 if none can.
    fn trap_line(&self, e: &Expr<CTy>) -> u32 {
        let first = |xs: &mut dyn Iterator<Item = &Expr<CTy>>| {
            xs.map(|x| self.trap_line(x)).find(|&l| l != 0)
        };
        let inner = match &e.kind {
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => first(&mut xs.iter()),
            EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => first(&mut std::iter::once(&**x)),
            EK::Intr(_, args, _) => first(&mut args.iter().filter_map(|a| match a {
                Arg::Value(x) => Some(x),
                _ => None,
            })),
            _ => None,
        };
        match &e.kind {
            _ if inner.is_some() => inner.unwrap_or(0),
            EK::Intr(op, _, site) if ops::can_fault(*op) => self.line(*site),
            _ => 0,
        }
    }
    /// Definition order for C++: a type comes after every type it holds by value. Storage
    /// (`std::vector<T>`) and references need only T's declaration, which is what lets a
    /// function value reach itself through a list.
    fn by_value_order(&self) -> Vec<CTy> {
        fn visit(e: &Emit, t: &CTy, done: &mut HashSet<CTy>, out: &mut Vec<CTy>) {
            let t = e.p.rep(t);
            let parts: Vec<CTy> = match t {
                CTy::Struct(..) => e.p.parts(t),
                CTy::Clo(k) => e.p.captures(k),
                CTy::Fn(_, _, ms) => ms.iter().map(|k| CTy::Clo(Box::new(k.clone()))).collect(),
                _ => return,
            };
            if !done.insert(t.clone()) {
                return;
            }
            for f in &parts {
                visit(e, f, done, out);
            }
            out.push(t.clone());
        }
        let (mut done, mut out) = (HashSet::new(), Vec::new());
        for t in &self.order {
            visit(self, t, &mut done, &mut out);
        }
        out
    }
    /// Names the type of every value built in place, which no local may hold.
    fn name_built(&mut self, ss: &[Stmt<CTy>]) {
        fn expr(e: &mut Emit, x: &Expr<CTy>) {
            match &x.kind {
                EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                    e.name(&x.ty);
                    xs.iter().for_each(|y| expr(e, y));
                }
                EK::MakeUnion(_, y) => {
                    e.name(&x.ty);
                    expr(e, y);
                }
                EK::Inject(y) | EK::Widen(y) => expr(e, y),
                EK::Intr(_, args, _) | EK::Call(_, args, _) => args.iter().for_each(|a| {
                    if let Arg::Value(y) = a {
                        expr(e, y)
                    }
                }),
                EK::CallValue(c, xs, _) => {
                    expr(e, c);
                    xs.iter().for_each(|a| {
                        if let Arg::Value(y) = a {
                            expr(e, y)
                        }
                    });
                }
                _ => {}
            }
        }
        for st in ss {
            match st {
                Stmt::Let(_, x) | Stmt::Assign(_, x) | Stmt::Expr(x) | Stmt::Yield(x) => {
                    expr(self, x)
                }
                Stmt::Return(x) => x.iter().for_each(|x| expr(self, x)),
                // Optimized IR, which this prints, has none.
                Stmt::Fact(_) => {}
                Stmt::Check { cond, .. } => expr(self, cond),
                Stmt::If(c, a, b) => {
                    expr(self, c);
                    self.name_built(a);
                    self.name_built(b);
                }
                Stmt::Loop(a, b, _) => {
                    self.name_built(a);
                    self.name_built(b);
                }
                Stmt::Switch(c, arms) => {
                    expr(self, c);
                    arms.iter().for_each(|a| self.name_built(a));
                }
                Stmt::Region { args, body, .. } => {
                    args.iter().for_each(|a| {
                        if let Arg::Value(y) = a {
                            expr(self, y)
                        }
                    });
                    self.name_built(body);
                }
                Stmt::Event(cpl_next_ir::ir::EventPoint { vals: xs, .. }) => {
                    xs.iter().for_each(|x| expr(self, x))
                }
                Stmt::Break | Stmt::Continue | Stmt::LendOut(_) | Stmt::Drop(_) => {}
            }
        }
    }
    fn name(&mut self, t: &CTy) -> String {
        if let Some(n) = self.names.get(t) {
            return n.clone();
        }
        let rep = self.p.rep(t);
        if rep != t {
            let n = self.name(rep);
            self.names.insert(t.clone(), n.clone());
            return n;
        }
        let n = match t {
            CTy::Int | CTy::Range(..) | CTy::RangeTo(..) | CTy::Dom(_) | CTy::Error => {
                "int64_t".to_string()
            }
            CTy::Bool => "bool".to_string(),
            CTy::Char => "uint8_t".to_string(),
            CTy::U64 => "uint64_t".to_string(),
            CTy::I128 => "__int128".to_string(),
            CTy::F64 => "double".to_string(),
            // A constant argument only names an instance: no value has it as its type.
            CTy::Unit | CTy::Const(_) => "cpl_unit".to_string(),
            CTy::Raw(e) if **e == CTy::Bool => format!("std::vector<{BOOL_CELL}>"),
            CTy::Raw(e) => format!("std::vector<{}>", self.name(e)),
            CTy::Ref(e) => format!("{}*", self.name(e)),
            CTy::Lent(e) => format!("{} const*", self.name(e)),
            CTy::Struct(..) => {
                let n = format!("S{}", self.names.len());
                self.names.insert(t.clone(), n.clone());
                for f in self.p.parts(t) {
                    self.name(&f);
                }
                self.order.push(t.clone());
                n
            }
            CTy::Clo(k) => {
                let n = format!("C{}", self.names.len());
                self.names.insert(t.clone(), n.clone());
                for f in self.p.captures(k) {
                    self.name(&f);
                }
                self.order.push(t.clone());
                n
            }
            CTy::Fn(_, _, ms) => {
                let n = format!("U{}", self.names.len());
                self.names.insert(t.clone(), n.clone());
                for k in ms {
                    self.name(&CTy::Clo(Box::new(k.clone())));
                }
                self.order.push(t.clone());
                n
            }
        };
        self.names.insert(t.clone(), n.clone());
        n
    }
    fn sig(&self, i: usize, f: &Func<CTy>) -> String {
        let ps: Vec<String> = f
            .params
            .iter()
            .enumerate()
            .map(|(k, (l, lent))| {
                let t = &self.names[&f.locals[*l]];
                if *lent {
                    format!("{t}& l{l}")
                } else if f.views.get(k).copied().unwrap_or(false) {
                    format!("{t} const& l{l}")
                } else {
                    format!("{t} l{l}")
                }
            })
            .collect();
        if let Some((lend, t)) = &f.region {
            let mut ps = ps;
            if self.recursive[i] {
                ps.push(format!(
                    "cpl_body<{}{}> body",
                    self.names[t],
                    if *lend { "&" } else { "" }
                ));
                return format!("static int f{i}({})", ps.join(", "));
            }
            ps.push("B&& body".to_string());
            return format!("template <class B> static int f{i}({})", ps.join(", "));
        }
        format!("static {} f{i}({})", self.names[&f.ret], ps.join(", "))
    }
    /// The type a generator or lender hands to the caller's code.
    fn locals_of(&self, f: usize, _lend: bool) -> CTy {
        self.funcs[f]
            .region
            .as_ref()
            .map(|(_, t)| t.clone())
            .unwrap_or(CTy::Unit)
    }
    fn place(&self, p: &Place) -> String {
        match p {
            Place::Local(l) => format!("l{l}"),
            Place::Global(g) => format!("g{g}"),
            Place::Field(b, i) => format!("{}.f{i}", self.place(b)),
            Place::Variant(b, i) => format!("{}.v{i}", self.place(b)),
            Place::Deref(b) | Place::Through(b) => format!("(*{})", self.place(b)),
            Place::Slot(b, l) => format!("{}[l{l}]{}", self.place(b), self.cell_part(p)),
        }
    }
    /// The type of the value at `p`, as the layout table gives its parts.
    fn place_ty(&self, p: &Place) -> CTy {
        match p {
            Place::Local(l) => self.locals.get()[*l].clone(),
            Place::Global(g) => self.p.globals[*g].clone(),
            Place::Field(b, i) | Place::Variant(b, i) => {
                let t = self.place_ty(b);
                (self.lays.get(self.p.rep(t.unlent())))
                    .and_then(|l| self.lays.part(l, *i))
                    .map_or(CTy::Error, |(_, l)| self.lays.ty[l as usize].clone())
            }
            Place::Deref(b) => match self.place_ty(b).unlent() {
                CTy::Ref(t) => (**t).clone(),
                _ => CTy::Error,
            },
            Place::Through(b) => self.place_ty(b).unlent().clone(),
            Place::Slot(b, _) => match self.place_ty(b).unlent() {
                CTy::Raw(e) => (**e).clone(),
                _ => CTy::Error,
            },
        }
    }
    /// What follows a cell of the storage at `p`'s base to name its value: a Bool cell's Bool.
    fn cell_part(&self, p: &Place) -> &'static str {
        match p {
            Place::Slot(..) if self.place_ty(p) == CTy::Bool => ".f0",
            _ => "",
        }
    }
    fn arg(&self, a: &Arg<CTy>) -> String {
        match a {
            Arg::Value(v) => self.expr(v),
            Arg::View(p) | Arg::Lend(p) => self.place(p),
        }
    }
    /// A struct's field types, in the layout table's order (not a closure's or a union's).
    fn fields(&self, t: &CTy) -> Option<Vec<CTy>> {
        let t = self.p.rep(t);
        let l = (self.lays.get(t)).filter(|_| matches!(t, CTy::Struct(..)))?;
        match &self.lays.shape[l as usize] {
            Shape::Struct(fs) => Some(
                fs.iter()
                    .map(|(_, f)| self.lays.ty[*f as usize].clone())
                    .collect(),
            ),
            _ => None,
        }
    }
    fn expr(&self, e: &Expr<CTy>) -> String {
        let list = |xs: &[Expr<CTy>]| {
            xs.iter()
                .map(|x| self.expr(x))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match &e.kind {
            EK::Int(i) if *i == i64::MIN => "INT64_MIN".to_string(),
            EK::Int(i) => format!("INT64_C({i})"),
            // The shortest decimal that reads back as these bits.
            EK::F64(b) => format!("{:?}", f64::from_bits(*b)),
            EK::Bool(b) => b.to_string(),
            EK::Text(t) => {
                let lit: String = t
                    .bytes()
                    .map(|b| format!("\\x{b:02x}"))
                    .collect::<Vec<_>>()
                    .join("\"\"");
                let ty = &self.names[&e.ty];
                format!(
                    "[] {{ std::string_view s(\"{lit}\", {}); return {ty}(s.begin(), s.end()); }}()",
                    t.len()
                )
            }
            EK::Unit => "cpl_unit{}".to_string(),
            EK::DomLen(_) | EK::DomLo(_) | EK::DomHeld(_) | EK::DomCounted(_) => {
                "/* unresolved domain value */".to_string()
            }
            EK::HasBound(..) => "/* undecided bound test */".to_string(),
            EK::TypeValue(_) => "/* ungiven value parameter */".to_string(),
            EK::Copy(p) => self.place(p),
            EK::Move(p) => format!("std::move({})", self.place(p)),
            EK::Lent(p) => format!("(&{})", self.place(p)),
            EK::AddrOf(p) => format!("(&{})", self.place(p)),
            EK::Tag(p) => format!("{}.tag", self.place(p)),
            EK::MakeStruct(xs) if self.fields(&e.ty).is_some() => {
                // A lent slot filled from a lent place gets the pointer, not what it points at.
                let fs = self.fields(&e.ty).unwrap_or_default();
                let xs: Vec<String> = (xs.iter().zip(&fs))
                    .map(|(x, f)| match (&x.kind, f) {
                        (EK::Copy(Place::Deref(q) | Place::Through(q)), CTy::Lent(_)) => {
                            self.place(q)
                        }
                        _ => self.expr(x),
                    })
                    .collect();
                format!("{}{{{}}}", self.names[&e.ty], xs.join(", "))
            }
            EK::MakeStruct(xs) | EK::MakeClosure(xs) => {
                format!("{}{{{}}}", self.names[&e.ty], list(xs))
            }
            EK::MakeUnion(i, x) => format!("{}::m{i}({})", self.names[&e.ty], self.expr(x)),
            EK::Inject(x) | EK::Widen(x) => self.expr(x),
            EK::Call(Target::Inst(f), args, site) if let Some(op) = self.funcs[*f].fast => self
                .expr(&Expr {
                    kind: EK::Intr(op, args.clone(), *site),
                    ty: e.ty.clone(),
                    site: e.site,
                }),
            EK::Call(Target::Inst(f), args, _) => format!(
                "f{f}({})",
                args.iter()
                    .map(|a| self.arg(a))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            EK::Call(..) | EK::CallValue(..) | EK::Pass(..) => "/* not canonical */".to_string(),
            EK::Intr(op, args, _) => {
                let a: Vec<String> = args.iter().map(|a| self.arg(a)).collect();
                let first = match args.first() {
                    Some(Arg::Value(x)) => ops::Operand::of(&x.ty),
                    _ => ops::Operand::Other,
                };
                // The storage an op makes or reaches: its result's type, else its first operand's.
                let raw = match (&e.ty, args.first()) {
                    (CTy::Raw(x), _) => Some((**x).clone()),
                    (_, Some(Arg::Value(x))) => match x.ty.unlent() {
                        CTy::Raw(x) => Some((**x).clone()),
                        _ => None,
                    },
                    (_, Some(Arg::View(p) | Arg::Lend(p))) => match self.place_ty(p).unlent() {
                        CTy::Raw(x) => Some((**x).clone()),
                        _ => None,
                    },
                    _ => None,
                };
                let bool_cell = raw == Some(CTy::Bool);
                let mut text =
                    ops::cpp_text(*op, first).replace("$>", if bool_cell { ".f0" } else { "" });
                for (k, x) in a.iter().enumerate() {
                    let cell = if bool_cell {
                        format!("{BOOL_CELL}{{{x}}}")
                    } else {
                        x.clone()
                    };
                    text = text.replace(&format!("$<{k}"), &cell);
                }
                text = text.replace("$*", &a.join(", "));
                for (k, x) in a.iter().enumerate().rev() {
                    text = text.replace(&format!("${k}"), x);
                }
                if let Some(cell) = self.cells.get(&e.ty) {
                    text = text.replace("$W", &format!("INT64_C({cell})"));
                }
                match self.names.get(self.p.rep(&e.ty)) {
                    Some(t) => text.replace("$T", t),
                    None => text,
                }
            }
        }
    }
    fn leave(&self, what: Leave, ctx: Ctx) -> String {
        match (what, ctx.inner) {
            (Leave::Break, Inner::Loop(_)) => "break;".to_string(),
            (Leave::Break, Inner::Region(_)) => "return 1;".to_string(),
            (Leave::Continue, Inner::Loop(l)) => format!("goto next{l};"),
            (Leave::Continue, Inner::Region(false)) => "return 0;".to_string(),
            (Leave::Continue, Inner::Region(true)) => "return 3;".to_string(),
            // A `return` that was carried out of a region body.
            (Leave::Return, _) if ctx.in_lambda => "return 2;".to_string(),
            (Leave::Return, _) if ctx.fn_region => "return cpl_code;".to_string(),
            (Leave::Return, _) => "return cpl_ret;".to_string(),
            (Leave::Break | Leave::Continue, Inner::None) => "/* nothing to leave */;".to_string(),
        }
    }
    fn block(&self, b: &[Stmt<CTy>], depth: usize, s: &mut String, label: &mut usize, ctx: Ctx) {
        let pad = "    ".repeat(depth);
        for st in b {
            // `cpl_at` is set where the interpreter sets `Machine::at`: at an operation that can
            // trap, and around a call, which may run other lines of the user's file.
            let around = match st {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) => match &e.kind {
                    EK::Call(_, _, site) => Some(self.line(*site)),
                    _ => None,
                },
                Stmt::Region { site, .. } => Some(self.line(*site)),
                Stmt::Yield(_) | Stmt::LendOut(_) => Some(0),
                _ => None,
            };
            let read = match st {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) | Stmt::Yield(e) => Some(e),
                Stmt::If(e, ..) | Stmt::Switch(e, _) | Stmt::Return(Some(e)) => Some(e),
                _ => None,
            };
            let line = read.map_or(0, |e| self.trap_line(e));
            if line != 0 && around.is_none() {
                put_line!(s, "{pad}cpl_at = {line};");
            }
            match around {
                Some(0) => put_line!(s, "{pad}{{ int cpl_was = cpl_at;"),
                Some(line) => put_line!(s, "{pad}{{ const int cpl_was = cpl_at = {line};"),
                None => {}
            }
            match st {
                Stmt::Let(l, e) => put_line!(s, "{pad}l{l} = {};", self.expr(e)),
                Stmt::Assign(p, e) => put_line!(s, "{pad}{} = {};", self.place(p), self.expr(e)),
                Stmt::Expr(e) => put_line!(s, "{pad}(void)({});", self.expr(e)),
                Stmt::Fact(_) => {}
                Stmt::If(c, a, b2) => {
                    put_line!(s, "{pad}if ({}) {{", self.expr(c));
                    self.block(a, depth + 1, s, label, ctx);
                    if !b2.is_empty() {
                        put_line!(s, "{pad}}} else {{");
                        self.block(b2, depth + 1, s, label, ctx);
                    }
                    put_line!(s, "{pad}}}");
                }
                Stmt::Loop(body, step, _) => {
                    *label += 1;
                    let me = *label;
                    put_line!(s, "{pad}for (;;) {{");
                    self.block(
                        body,
                        depth + 1,
                        s,
                        label,
                        Ctx {
                            inner: Inner::Loop(me),
                            ..ctx
                        },
                    );
                    put_line!(s, "{pad}    next{me}:;");
                    self.block(
                        step,
                        depth + 1,
                        s,
                        label,
                        Ctx {
                            inner: Inner::None,
                            ..ctx
                        },
                    );
                    put_line!(s, "{pad}}}");
                }
                // Printed as a chain of tests, so a `break` inside an arm still leaves the loop around it.
                Stmt::Switch(c, arms) => {
                    for (i, a) in arms.iter().enumerate() {
                        let head = if i == 0 {
                            format!("{pad}if")
                        } else {
                            format!("{pad}}} else if")
                        };
                        put_line!(s, "{head} ({} == {i}) {{", self.expr(c));
                        self.block(a, depth + 1, s, label, ctx);
                    }
                    if !arms.is_empty() {
                        put_line!(s, "{pad}}}");
                    }
                }
                Stmt::Break => put_line!(s, "{pad}{}", self.leave(Leave::Break, ctx)),
                Stmt::Continue => put_line!(s, "{pad}{}", self.leave(Leave::Continue, ctx)),
                Stmt::Return(e) => {
                    if ctx.in_lambda || ctx.fn_region {
                        if let (Some(e), false) = (e, ctx.fn_region) {
                            put_line!(s, "{pad}cpl_ret = {};", self.expr(e));
                        }
                        put_line!(s, "{pad}{}", self.leave(Leave::Return, ctx));
                    } else {
                        match e {
                            Some(e) => put_line!(s, "{pad}return {};", self.expr(e)),
                            None => put_line!(s, "{pad}return cpl_unit{{}};"),
                        }
                    }
                }
                // The caller's code is a C++ lambda the callee calls. Its result says how it left:
                // 0 went on, 1 `break`, 2 `return`, 3 `continue` of a loop around a lend.
                Stmt::Region {
                    target,
                    args,
                    var,
                    lend,
                    body,
                    ..
                } => {
                    let Target::Inst(f) = target else { continue };
                    let mut a: Vec<String> = args.iter().map(|a| self.arg(a)).collect();
                    let vt = &self.names[&self.locals_of(*f, *lend)];
                    let mut lam = String::new();
                    self.block(
                        body,
                        depth + 2,
                        &mut lam,
                        label,
                        Ctx {
                            inner: Inner::Region(*lend),
                            in_lambda: true,
                            fn_region: ctx.fn_region,
                        },
                    );
                    put_line!(s, "{pad}{{");
                    put_line!(s, "{pad}    auto code = [&]({vt}{} l{var}) -> int {{\n{lam}{pad}        return 0;\n{pad}    }};", if *lend { "&" } else { "" });
                    a.push("code".to_string());
                    put_line!(s, "{pad}    int c = f{f}({});", a.join(", "));
                    put_line!(s, "{pad}    cpl_at = cpl_was;");
                    put_line!(s, "{pad}    if (c == 2) {}", self.leave(Leave::Return, ctx));
                    if *lend && !matches!(ctx.inner, Inner::None) {
                        put_line!(s, "{pad}    if (c == 1) {}", self.leave(Leave::Break, ctx));
                        put_line!(s, "{pad}    if (c == 3) {}", self.leave(Leave::Continue, ctx));
                    }
                    put_line!(s, "{pad}}}");
                }
                // A generator stops as soon as the caller's code leaves.
                Stmt::Yield(e) if ctx.in_lambda => put_line!(
                    s,
                    "{pad}{{ int c = body({}); cpl_at = cpl_was; if (c) {{ cpl_code = c; return 2; }} }}",
                    self.expr(e)
                ),
                Stmt::Yield(e) => put_line!(
                    s,
                    "{pad}{{ int c = body({}); cpl_at = cpl_was; if (c) return c; }}",
                    self.expr(e)
                ),
                // Events go to the trace stream in order (`cpl_tput`).
                Stmt::Event(ev) => {
                    // The code that shows an event's value places no events of its own. The
                    // values are shown before the event is written, so one that traps leaves
                    // no event, as on the engine.
                    let label = format!("ev {}", ev.label(self.funcs));
                    put_line!(s, "{pad}if (!cpl_capture) {{ std::string cpl_e; cpl_capture = &cpl_e;");
                    for v in &ev.vals {
                        put_line!(s, "{pad}cpl_e += ' '; {};", self.expr(v));
                    }
                    put_line!(s, "{pad}cpl_capture = nullptr; cpl_tput({label:?}, {}); cpl_tput(cpl_e.data(), cpl_e.size()); cpl_tput(\"\\n\", 1); }}", label.len());
                }
                // A lender finishes its own code first; the caller leaves after it.
                Stmt::LendOut(p) => put_line!(s, "{pad}cpl_code = body({});", self.place(p)),
                // Ownership's release runs here; a local in `Func::drops` is released when its
                // scope ends, and a value moved out of it was left empty.
                Stmt::Drop(p) => put_line!(s, "{pad}{} = {{}};", self.place(p)),
                Stmt::Check {
                    kind,
                    cond,
                    msg,
                    site,
                } => put_line!(
                    s,
                    "{pad}if (!{}) {{ {}cpl_trap({:?}, {msg:?}); }}",
                    self.expr(cond),
                    if self.line(*site) != 0 {
                        format!("cpl_at = {}; ", self.line(*site))
                    } else {
                        String::new()
                    },
                    kind.code().0
                ),
            }
            if around.is_some() {
                put_line!(s, "{pad}cpl_at = cpl_was; }}");
            }
        }
    }
}

/// A generator or lender that can call itself cannot take the caller's code as a template
/// parameter: each level would be a new type. Those take it as two words.
fn recursive_regions(funcs: &[Func<CTy>]) -> Vec<bool> {
    fn edges(b: &[Stmt<CTy>], out: &mut Vec<usize>) {
        fn ex(e: &Expr<CTy>, out: &mut Vec<usize>) {
            if let EK::Call(Target::Inst(j), _, _) = &e.kind {
                out.push(*j);
            }
        }
        for s in b {
            match s {
                Stmt::Let(_, e) | Stmt::Assign(_, e) | Stmt::Expr(e) => ex(e, out),
                Stmt::If(_, a, b2) | Stmt::Loop(a, b2, _) => {
                    edges(a, out);
                    edges(b2, out);
                }
                Stmt::Switch(_, arms) => arms.iter().for_each(|a| edges(a, out)),
                Stmt::Region { target, body, .. } => {
                    if let Target::Inst(j) = target {
                        out.push(*j);
                    }
                    edges(body, out);
                }
                _ => {}
            }
        }
    }
    let graph: Vec<Vec<usize>> = funcs
        .iter()
        .map(|f| {
            let mut out = Vec::new();
            edges(&f.body, &mut out);
            out
        })
        .collect();
    (0..funcs.len())
        .map(|i| {
            if funcs[i].region.is_none() {
                return false;
            }
            let mut seen = vec![false; funcs.len()];
            let mut stack = graph[i].clone();
            while let Some(j) = stack.pop() {
                if j == i {
                    return true;
                }
                if !std::mem::replace(&mut seen[j], true) {
                    stack.extend(graph[j].iter().copied());
                }
            }
            false
        })
        .collect()
}

/// The runtime's host glue: what a run needs of its host and the engine has no meaning for (the
/// trace buffer, the trap's exit, the stack's guard and count, a generator's thunk). None of
/// these computes a value; every other helper is an `ops` row's or on its way to one.
pub const GLUE: &[&str] = &[
    "cpl_at",
    "cpl_capture",
    "cpl_tb",
    "cpl_tn",
    "cpl_tput",
    "cpl_tflush",
    "CPL_NORETURN",
    "cpl_trap",
    "cpl_fail",
    "cpl_segv",
    "cpl_altstack",
    "__asan_default_options",
    "cpl_guard_stack",
    "cpl_host_got",
    "cpl_host_base",
    "cpl_fn_at",
    "cpl_fns_at",
    "cpl_fns_n",
    "cpl_sp",
    "cpl_frame",
    "cpl_fill",
    "cpl_args",
    "cpl_body",
];

/// The runtime's GLUE, which `next_cpp_glue_lines` counts apart from its value runtime.
#[cfg(test)]
const GLUE_TEXT: [&str; 5] = [GLUE_INCLUDES, GLUE_TRAP, GLUE_STACK, GLUE_INPUT, GLUE_THUNK];

#[cfg(test)]
#[path = "../../cpl-cli/tests/support/cxx.rs"]
mod cxx;
pub mod host;

/// The C++ runtime's helpers against `ops`, row by row, on the edges of each operand's range.
#[cfg(test)]
mod tests {
    use super::*;
    use cpl_next_ir::ops::Fault;
    use std::fmt::Display;

    /// Every `GLUE` name is one the runtime defines.
    #[test]
    fn the_glue_is_the_runtimes() {
        let glue = GLUE_TEXT.concat();
        for g in GLUE {
            assert!(glue.contains(g), "{g}");
        }
    }

    /// No GLUE line computes a value: the `cpl_` names it uses are GLUE's own (and the
    /// trap table `cpl_fail` reads), never a value helper's, an op row's or a CP value type's, so its
    /// arithmetic and container calls are on its own state; and each name it defines is on the
    /// frozen `GLUE` list (decision 715's GLUE ruling).
    #[test]
    fn no_glue_line_computes_a_value() {
        let names = |text: &str| -> Vec<String> {
            let b = text.as_bytes();
            let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
            let mut out = Vec::new();
            let mut i = 0;
            while i < b.len() {
                if text[i..].starts_with("cpl_") && (i == 0 || !word(b[i - 1])) {
                    let n = b[i..].iter().take_while(|&&c| word(c)).count();
                    out.push(text[i..i + n].to_string());
                    i += n;
                } else {
                    i += 1;
                }
            }
            out
        };
        // No value type, value helper or op row is on the list.
        let value = no_parts("cpl_unit")
            + &with_parts(BOOL_CELL, &[])
            + &ops::cpp_runtime()
            + &ops::cpp_rand();
        // A runtime line defines the first `cpl_` name of a `static`, `struct` or noreturn head.
        let defined: Vec<String> = value
            .lines()
            .map(|l| l.trim_start())
            .map(|l| {
                if l.starts_with("template <") {
                    l.split_once("> ").map_or(l, |x| x.1)
                } else {
                    l
                }
            })
            .filter(|l| {
                ["static", "struct", "CPL_NORETURN"]
                    .iter()
                    .any(|h| l.starts_with(h))
            })
            .filter_map(|l| names(l).into_iter().next())
            .collect();
        for g in GLUE {
            assert!(
                !defined.iter().any(|d| d == g),
                "{g} is on the GLUE list but the value runtime defines it"
            );
        }
        let table = names(&ops::cpp_trap_table());
        // The input state (`ops::CPP_INPUT`), which GLUE's fill and argument line set up.
        let state = names(ops::CPP_INPUT);
        for text in GLUE_TEXT {
            for (k, line) in text.lines().enumerate() {
                for n in names(line) {
                    assert!(
                        GLUE.contains(&n.as_str()) || table.contains(&n) || state.contains(&n),
                        "GLUE line {k} names {n}, not GLUE's: {line}"
                    );
                }
            }
        }
        // Nor does GLUE name an op: no `cpl_` name any op of `ops.rs` is spelt with, but the
        // input state an input op reads.
        let kinds = [
            ops::Operand::Int,
            ops::Operand::U64,
            ops::Operand::I128,
            ops::Operand::F64,
            ops::Operand::Bool,
            ops::Operand::Char,
            ops::Operand::Other,
        ];
        let glue = names(&GLUE_TEXT.concat());
        for &(name, i) in ops::INTRINSICS {
            let Some(op) = i.op() else { continue };
            for k in kinds {
                for n in names(&ops::cpp_text(op, k)) {
                    assert!(
                        GLUE.contains(&n.as_str()) || state.contains(&n) || !glue.contains(&n),
                        "GLUE names {n}, which op {name} is spelt with"
                    );
                }
            }
        }
    }

    /// An `F64` as C's `%a` prints it, so a result compares bit for bit.
    fn hex(x: f64) -> String {
        if x.is_nan() {
            return if x.is_sign_negative() { "-nan" } else { "nan" }.to_string();
        }
        if x.is_infinite() {
            return if x < 0.0 { "-inf" } else { "inf" }.to_string();
        }
        let sign = if x.is_sign_negative() { "-" } else { "" };
        let bits = x.to_bits();
        let (e, m) = ((bits >> 52) & 0x7ff, bits & ((1 << 52) - 1));
        if e == 0 && m == 0 {
            return format!("{sign}0x0p+0");
        }
        let (lead, e) = if e == 0 {
            (0, -1022)
        } else {
            (1, e as i64 - 1023)
        };
        let mut digits = format!("{m:013x}");
        while digits.ends_with('0') {
            digits.pop();
        }
        let dot = if digits.is_empty() { "" } else { "." };
        format!("{sign}0x{lead}{dot}{digits}p{e:+}")
    }

    fn expect<T: Display>(r: Result<T, Fault>) -> String {
        match r {
            Ok(v) => format!("{v}\n"),
            Err(f) => format!("trap: {}: line 0: {}\n", f.code(), f.message()),
        }
    }

    /// An op as the emitter spells it on `Int` storage.
    fn spell(op: Intr, args: &[&str]) -> String {
        let mut s = (ops::cpp_text(op, ops::Operand::Other).replace("$>", ""))
            .replace("$W", "INT64_C(8)")
            .replace("$T", "std::vector<int64_t>");
        for (k, x) in args.iter().enumerate() {
            s = s.replace(&format!("$<{k}"), x).replace(&format!("${k}"), x);
        }
        s
    }

    #[test]
    fn runtime_agrees_with_ops() {
        let memory = Limits::default().memory as i64;
        let ints = [
            -i64::MAX,
            -64,
            -3,
            -2,
            -1,
            0,
            1,
            2,
            3,
            62,
            63,
            64,
            1 << 32,
            i64::MAX,
        ];
        let words = [0, 1, 2, 3, 63, 64, 65, 1 << 32, 1 << 63, u64::MAX];
        let ops = [
            Intr::Add,
            Intr::Sub,
            Intr::Mul,
            Intr::Div,
            Intr::Rem,
            Intr::Pow,
            Intr::Shl,
            Intr::Shr,
            Intr::BitAnd,
            Intr::BitOr,
            Intr::BitXor,
        ];
        let (mut cases, mut want) = (Vec::new(), String::new());
        let mut case = |c: String, w: String| {
            cases.push(c);
            want.push_str(&w);
        };
        let call = |op: Intr, unsigned: bool, a: &str, b: &str| match ops::cpp(op, unsigned) {
            Some(ops::Cpp::Call(f)) => format!("{f}({a}, {b})"),
            Some(ops::Cpp::Infix(o)) => format!("({a} {o} {b})"),
            None => panic!("{op:?} has no C++"),
        };
        for a in ints {
            case(
                format!("printf(\"%lld\\n\", (long long)cpl_neg(INT64_C({a})));"),
                expect(ops::neg(a)),
            );
            case(
                format!(
                    "printf(\"%zu\\n\", {}.size());",
                    spell(Intr::RawNew, &[&format!("INT64_C({a})"), "INT64_C(0)"])
                ),
                expect(ops::storage_size(a, 8, memory)),
            );
            case(
                format!(
                    "std::vector<int64_t> r(3, 7); printf(\"%d\\n\", (int){});",
                    spell(Intr::RawGet, &["r", &format!("INT64_C({a})")])
                ),
                expect(ops::cell(a, 3, false).map(|_| 7)),
            );
            case(
                format!(
                    "std::vector<int64_t> r(3); {}; printf(\"7\\n\");",
                    spell(Intr::RawSet, &["r", &format!("INT64_C({a})"), "INT64_C(7)"])
                ),
                expect(ops::cell(a, 3, true).map(|_| 7)),
            );
        }
        let wrapping = [
            Intr::AddWrap,
            Intr::SubWrap,
            Intr::MulWrap,
            Intr::PowWrap,
            Intr::ShlWrap,
        ];
        for op in wrapping {
            for a in ints {
                for b in ints {
                    let c = call(
                        op,
                        false,
                        &format!("INT64_C({a})"),
                        &format!("INT64_C({b})"),
                    );
                    case(
                        format!("printf(\"%lld\\n\", (long long){c});"),
                        expect(ops::int(op, a, b)),
                    );
                }
            }
        }
        for op in ops {
            for a in ints {
                for b in ints {
                    let c = call(
                        op,
                        false,
                        &format!("INT64_C({a})"),
                        &format!("INT64_C({b})"),
                    );
                    case(
                        format!("printf(\"%lld\\n\", (long long){c});"),
                        expect(ops::int(op, a, b)),
                    );
                }
            }
            let shift = matches!(op, Intr::Shl | Intr::Shr);
            for a in words {
                // A shift's amount is an `Int`, given to `ops::word` as its bits.
                let amounts: Vec<u64> = if shift {
                    ints.iter().map(|b| *b as u64).collect()
                } else {
                    words.to_vec()
                };
                for b in amounts {
                    let bs = if shift {
                        format!("INT64_C({})", b as i64)
                    } else {
                        format!("UINT64_C({b})")
                    };
                    let c = call(op, true, &format!("UINT64_C({a})"), &bs);
                    case(
                        format!("printf(\"%llu\\n\", (unsigned long long){c});"),
                        expect(ops::word(op, a, b)),
                    );
                }
            }
        }
        for a in words {
            case(
                format!("printf(\"%lld\\n\", (long long)cpl_int_of_u64(UINT64_C({a})));"),
                expect(ops::int_of_u64(a)),
            );
            for (op, f) in [
                (Intr::Popcount, "cpl_popcount"),
                (Intr::Ctz, "cpl_ctz"),
                (Intr::Clz, "cpl_clz"),
                (Intr::BitWidth, "cpl_bit_width"),
                (Intr::BitCeil, "cpl_bit_ceil"),
            ] {
                case(
                    format!("printf(\"%lld\\n\", (long long){f}(UINT64_C({a})));"),
                    expect(ops::bit_count(op, a)),
                );
            }
        }
        for (op, f) in [
            (Intr::CheckKey, "cpl_check_key"),
            (Intr::CheckRange, "cpl_check_range"),
            (Intr::CheckVariant, "cpl_check_variant"),
            (Intr::CheckToken, "cpl_check_token"),
            (Intr::CheckInput, "cpl_check_input"),
        ] {
            for ok in [true, false] {
                case(
                    format!("{f}({ok}); printf(\"0\\n\");"),
                    expect(ops::check(op, ok).map(|_| 0)),
                );
            }
        }
        let floats = [
            -1e300,
            -9223372036854775808.0,
            -2.5,
            -1.0,
            -0.5,
            0.0,
            0.5,
            1.5,
            2.0,
            9223372036854774784.0,
            9223372036854775808.0,
            f64::NAN,
            f64::INFINITY,
        ];
        for x in floats {
            let c = format!("{:?}", f64::from_bits(x.to_bits()));
            let lit = if x.is_nan() {
                "__builtin_nan(\"\")".to_string()
            } else if x.is_infinite() {
                "__builtin_inf()".to_string()
            } else {
                c
            };
            for r in [
                Rounding::Floor,
                Rounding::Ceil,
                Rounding::Round,
                Rounding::Trunc,
            ] {
                case(
                    format!(
                        "printf(\"%lld\\n\", (long long)cpl_int_of_f64({}({lit})));",
                        r.cpp()
                    ),
                    expect(ops::to_int(r, x)),
                );
            }
            for f in [
                FloatFn::Sqrt,
                FloatFn::Sin,
                FloatFn::Cos,
                FloatFn::Tan,
                FloatFn::Asin,
                FloatFn::Acos,
                FloatFn::Atan2,
                FloatFn::Hypot,
                FloatFn::Exp,
                FloatFn::Ln,
            ] {
                case(
                    format!("printf(\"%a\\n\", {}({lit}, 0.75));", f.cpp()).replace(
                        ", 0.75)",
                        if matches!(f, FloatFn::Atan2 | FloatFn::Hypot) {
                            ", 0.75)"
                        } else {
                            ")"
                        },
                    ),
                    format!("{}\n", hex(ops::float_fn(f, x, 0.75).unwrap())),
                );
            }
        }
        let long = "9".repeat(40);
        for t in [
            "0",
            "-0",
            "+5",
            "007",
            "-",
            "+",
            "1-",
            "--1",
            "+-1",
            "12a",
            "9223372036854775807",
            "9223372036854775808",
            "-9223372036854775807",
            "-9223372036854775808",
            "+9223372036854775808",
            &long,
        ] {
            let want = match ops::read_int(Some(t)) {
                Ok(v) => format!("{v}\n"),
                Err(f) => {
                    let msg = cpl_next_ir::run::Trap::at_token(f, Some(t)).msg;
                    format!("trap: {}: line 0: {msg}\n", f.code())
                }
            };
            case(
                format!("printf(\"%lld\\n\", (long long)cpl_int_token(std::string({t:?})));"),
                want,
            );
        }
        for t in [
            "",
            " ",
            "12 34",
            " 7 \t\r\nx",
            "ab\n",
            "\t\r \n\n",
            "x  \r",
            "-5\r\n",
        ] {
            let (b, n) = (t.as_bytes(), t.len());
            let v = format!("std::string_view({t:?}, {n})");
            for i in 0..=n {
                for (f, r) in [
                    ("skip_space", ops::skip_space(b, i)),
                    ("skip_word", ops::skip_word(b, i)),
                    ("skip_blank", ops::skip_blank(b, i)),
                ] {
                    case(format!("printf(\"%zu\\n\", cpl_{f}({v}, {i}));"), expect(r));
                }
                for k in i..=n {
                    case(
                        format!("printf(\"%zu\\n\", cpl_after_token({v}, {i}, {k}));"),
                        expect(ops::after_token(b, i, k)),
                    );
                }
            }
        }
        for n in [i64::MIN + 1, -1, 0, 1, 2, 3, 4, i64::MAX] {
            case(
                format!("printf(\"%zu\\n\", cpl_out_len({n}LL, 3));"),
                expect(ops::out_len(n, 3)),
            );
        }
        for c in 0..=u8::MAX {
            case(
                format!("printf(\"%d\\n\", (int)cpl_space({c}));"),
                format!("{}\n", i32::from(ops::is_space(c))),
            );
        }
        let halves = |w: i128| format!("{} {}", (w as u128 >> 64) as u64, w as u64);
        let wide = |w: i128| {
            let (hi, lo) = ((w as u128 >> 64) as u64, w as u64);
            format!("(__int128)(((unsigned __int128)UINT64_C({hi}) << 64) | UINT64_C({lo}))")
        };
        let wides = [
            i128::MIN,
            -(1 << 100),
            -3,
            -2,
            -1,
            0,
            1,
            2,
            3,
            64,
            127,
            128,
            1 << 64,
            i128::MAX,
        ];
        let wide_ops = [
            Intr::Add,
            Intr::Sub,
            Intr::Mul,
            Intr::Div,
            Intr::Rem,
            Intr::Pow,
            Intr::BitAnd,
            Intr::BitOr,
            Intr::BitXor,
        ];
        for op in wide_ops {
            let Some(ops::Cpp::Call(f)) = ops::cpp_wide(op) else {
                panic!("{op:?} has no I128 C++ helper");
            };
            for a in wides {
                for b in wides {
                    case(
                        format!("__int128 r = {f}({}, {}); printf(\"%llu %llu\\n\", (unsigned long long)((unsigned __int128)r >> 64), (unsigned long long)r);", wide(a), wide(b)),
                        expect(ops::wide(op, a, b).map(halves)),
                    );
                }
            }
        }
        let floats = [
            0.0,
            -0.0,
            1.5,
            -2.25,
            1e300,
            -1e-300,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            -f64::NAN,
        ];
        for x in floats {
            let b = x.to_bits();
            case(
                format!("double x; uint64_t b = UINT64_C({b}); memcpy(&x, &b, 8); printf(\"%llu\\n\", (unsigned long long)cpl_f64_bits(x));"),
                format!("{b}\n"),
            );
        }
        let mut cpp = runtime(&Limits::default(), [1, 1], [0, 0]);
        cpp.push_str("#include <sys/wait.h>\nint main() {\n");
        for c in &cases {
            put_line!(
                cpp,
                "    fflush(stdout); if (fork() == 0) {{ dup2(1, 2); {{ {c} }} fflush(stdout); _exit(0); }} wait(nullptr);"
            );
        }
        cpp.push_str("}\n");
        let flags = ["-std=c++17", "-O1", "-w", "-x", "c++"];
        let (bin, _) = cxx::build(cpp.as_bytes(), &flags).unwrap();
        let out = std::process::Command::new(bin).output().unwrap();
        let got = String::from_utf8_lossy(&out.stdout);
        for ((c, g), w) in cases
            .iter()
            .zip(got.split_inclusive('\n'))
            .zip(want.split_inclusive('\n'))
        {
            assert_eq!(g, w, "{c}");
        }
        assert_eq!(got.lines().count(), cases.len());
    }
}
