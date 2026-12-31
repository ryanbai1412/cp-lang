//! The runtime every program's C++ starts from: headers, the trap, the stack's guard, input
//! and the generated rows, as text the printer lexes.
use crate::{values, BOOL_CELL};
use cpl_ir::ops;
use cpl_ir::run::{HostFailure, Limits};

/// GLUE: the host headers the runtime and the emitted program use.
pub(crate) const GLUE_INCLUDES: &str = r#"#include <cstdint>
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
#include <utility>
"#;

/// GLUE: the trace buffer, where an event showing a value captures what is written instead of
/// stdout (`cpl_capture`), and the trap. Under ASan a trap is an ordinary call (`CPL_NORETURN`): ASan
/// clears the whole stack before a noreturn call and warns on stderr past 64 MB of it, as the
/// run's host stack is. `CPL_L` heads a fn no call comes back to (`run::Stack::checked`), so
/// g++ inlines it where it fits, as it does `at` and `get` into a loop.
pub(crate) const GLUE_TRAP: &str = r#"// The innermost line of the user's file that is running (`ir::Site`).
static int cpl_at = 0; static std::string* cpl_capture = nullptr;
static char cpl_tb[1 << 16]; static size_t cpl_tn = 0;
static void cpl_tflush() { if (cpl_tn && write(2, cpl_tb, cpl_tn)) {} cpl_tn = 0; }
static void cpl_tput(const char* p, size_t n) { if (cpl_tn + n > sizeof cpl_tb) cpl_tflush(); if (n > sizeof cpl_tb) { if (write(2, p, n)) {} } else { memcpy(cpl_tb + cpl_tn, p, n); cpl_tn += n; } }
#ifdef __SANITIZE_ADDRESS__
#define CPL_NORETURN __attribute__((noipa, no_sanitize_address))
#else
#define CPL_NORETURN [[noreturn]]
#endif
#define CPL_L static inline
CPL_NORETURN static void cpl_trap(const char* code, const char* msg) {
    fflush(stdout); cpl_tflush();
    fprintf(stderr, "trap: %s: line %d: %s\n", code, cpl_at, msg);
    exit(3);
}
"#;

/// GLUE: a fault's trap, the stack's count and its guard, after the trap table
/// `ops::cpp_trap_table` writes.
/// `cpl_segv` runs uninstrumented: ASan would warn that its `_exit` leaves from the signal stack.
/// `cpl_sp` is the stack words the calls running take (`run::Stack`); a `cpl_frame` gives its
/// call's words back as it leaves.
pub(crate) const GLUE_STACK: &str = r#"CPL_NORETURN static void cpl_fail(int f) { cpl_trap(cpl_faults[f][0], cpl_faults[f][1]); }
static uint64_t cpl_sp = 0;
static int cpl_host_got = 0;
struct cpl_frame { uint64_t was; ~cpl_frame() { cpl_sp = was; } };
static char cpl_altstack[1 << 16];
__attribute__((no_sanitize_address)) static void cpl_segv(int) {
    // Only `write` is safe here: the line goes after the trace through its buffer (`cpl_tput`).
    cpl_tput(CPL_HOST_OVERFLOW[cpl_host_got], strlen(CPL_HOST_OVERFLOW[cpl_host_got]));
    cpl_tflush();
    _exit(CPL_HOST_OVERFLOW_EXIT);
}
#ifdef __SANITIZE_ADDRESS__
extern "C" const char* __asan_default_options() { return "handle_segv=0:handle_sigbus=0:use_sigaltstack=0"; }
#endif
static void cpl_guard_stack() {
    stack_t ss; ss.ss_sp = cpl_altstack; ss.ss_size = sizeof cpl_altstack; ss.ss_flags = 0;
    sigaltstack(&ss, nullptr);
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = cpl_segv; sa.sa_flags = SA_ONSTACK;
    sigaction(SIGSEGV, &sa, nullptr); sigaction(SIGBUS, &sa, nullptr);
}
"#;

/// The runtime's storage and input, after the rows `ops::cpp_runtime` writes.
pub(crate) fn runtime(limits: &Limits) -> String {
    let (table, rows, rand) = (ops::cpp_trap_table(), ops::cpp_runtime(), ops::cpp_rand());
    let refused = HostFailure::Refused;
    let host = |asan: bool| {
        let (tries, wanted) = (limits.host_tries(asan), limits.host_stack(asan));
        let lines: Vec<String> = (tries.iter())
            .map(|&got| format!("{:?}", HostFailure::overflow_line(got, wanted) + "\n"))
            .collect();
        let sizes: Vec<String> = tries.iter().map(|n| format!("{n}ULL")).collect();
        format!(
            "static const int CPL_HOST_TRIED = {};\nstatic const uint64_t CPL_HOST_TRIES[] = {{{}}};\n\
             static const char* const CPL_HOST_OVERFLOW[] = {{{}}};\n",
            tries.len(),
            sizes.join(", "),
            lines.join(", ")
        )
    };
    let memory = format!(
        "static const int64_t CPL_MEMORY = {}LL;\nstatic const uint64_t CPL_STACK_ROOM = {}ULL;\n\
         #ifdef __SANITIZE_ADDRESS__\n{}#else\n{}#endif\n\
         static const char* const CPL_HOST_REFUSED = {:?}; static const int CPL_HOST_REFUSED_EXIT = {};\n\
         static const int CPL_HOST_OVERFLOW_EXIT = {};\n",
        limits.memory,
        limits.stack_words(),
        host(true),
        host(false),
        format!("{}: {} MB\n", refused.line(), limits.stack >> 20),
        refused.exit(),
        HostFailure::Overflow.exit()
    );
    // `Unit` is laid out as nothing (`Shape::Zero`), as a struct with no parts is.
    let input = cpl_ir::ops::CPP_INPUT;
    let unit = no_parts("cpl_unit");
    // A Bool cell is a struct of its one Bool, as `std::vector<bool>` packs bits so its cells
    // could not be lent as `bool&`.
    let cell = with_parts(BOOL_CELL, &["bool f0;".to_string()]);
    format!(
        "{GLUE_INCLUDES}{}{unit}\n{cell}\n{GLUE_TRAP}{memory}{table}{rand}{GLUE_STACK}{rows}\
         {input}{GLUE_INPUT}{GLUE_THUNK}",
        values::GLUE_RAW
    )
}

/// A struct with no parts: one laid out as a word or nothing (`Shape::Zero`).
pub(crate) fn no_parts(n: &str) -> String {
    format!("struct {n} {{ }};")
}

/// A struct of `fs`, its parts in the layout table's order.
pub(crate) fn with_parts(n: &str, fs: &[String]) -> String {
    format!("struct {n} {{ {} }};", fs.join(" "))
}

/// GLUE: stdin, filled as the program asks for it.
pub(crate) const GLUE_INPUT: &str = r#"// Whether byte `j` past the read position of the input reads take (`ops::CPP_INPUT`) is in,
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
pub(crate) const GLUE_THUNK: &str = r#"// The caller's code handed to a generator or lender that calls itself: two words, not owning.
// Used only there; elsewhere the callee is a template and the code is inlined.
template <class T> struct cpl_body {
    void* env;
    int (*fn)(void*, T);
    template <class L> cpl_body(L& l) : env(&l), fn([](void* e, T x) -> int { return (*static_cast<L*>(e))(static_cast<T>(x)); }) {}
    int operator()(T x) const { return fn(env, static_cast<T>(x)); }
};
"#;

#[cfg(test)]
pub(crate) const GLUE_TEXT: [&str; 5] =
    [GLUE_INCLUDES, GLUE_TRAP, GLUE_STACK, GLUE_INPUT, GLUE_THUNK];
