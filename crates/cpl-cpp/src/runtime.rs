//! The runtime every program's C++ starts from, as a table of pieces, each with the names it
//! defines (`glue::Piece`): headers, storage, the trap, the stack's guard, input and the
//! generated rows. `glue::used` prints the pieces a program reaches.
use crate::glue::Piece;
use crate::BOOL_CELL;
use cpl_ir::ops;
use cpl_ir::run::{HostFailure, Limits};

/// GLUE: the host headers the runtime and the emitted program use.
const INCLUDES: &str = r##"#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cerrno>
#ifndef _WIN32
#include <pthread.h>
#include <csignal>
#endif
#include <cstring>
#include <unistd.h>
#include <new>
#include <vector>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
"##;

/// A table's rows: the names a piece defines, and its text.
type Rows = &'static [(&'static [&'static str], &'static str)];

/// GLUE: storage and the copy and release of a value (R1). A plain value copies its bits and
/// releases nothing; storage (`cpl_raw`) copies and releases cell by cell.
const RAW: Rows = &[
    (
        &["cpl_plain"],
        r##"// Whether a cell copies as its bytes: every type the emitter gives no copy of its own.
template <class T> struct cpl_plain : std::is_trivially_copyable<T> {};
"##,
    ),
    (
        &["cpl_clone"],
        r##"template <class T> static T cpl_clone(T x) {
    if constexpr (!cpl_plain<T>::value) cpl_fields(x, [](auto& field) { field = cpl_clone(field); });
    return x;
}
"##,
    ),
    (
        &["cpl_drop"],
        r##"template <class T> static void cpl_drop(T& x) {
    if constexpr (!cpl_plain<T>::value) cpl_fields(x, [](auto& field) { cpl_drop(field); });
}
"##,
    ),
    (
        &["cpl_raw"],
        r##"template <class T> struct cpl_raw;
template <class T> struct cpl_plain<cpl_raw<T>> : std::false_type {};
template <class T> struct cpl_raw {
    T* p = nullptr; int64_t n = 0;
    cpl_raw() = default;
    // Unset cells are never read, but overwriting or dropping an owning
    // cell releases its old value. Give only those cells an empty owner.
    static T* cells(int64_t k, bool clear) {
        if (!k) return nullptr;
        return clear ? new T[k]() : new T[k];
    }
    explicit cpl_raw(int64_t k) : p(cells(k, !cpl_plain<T>::value)), n(k) {}
    // Fill and clone write every cell directly before any release.
    cpl_raw(int64_t k, std::nullptr_t) : p(cells(k, false)), n(k) {}
    cpl_raw(int64_t k, T x) : cpl_raw(k, nullptr) { for (int64_t i = 1; i < k; i++) p[i] = cpl_clone(x); if (k) p[0] = x; else cpl_drop(x); }
    static cpl_raw of(const char* s, int64_t k) { cpl_raw r(k); for (int64_t i = 0; i < k; i++) r.p[i] = (T)(unsigned char)s[i]; return r; }
    T& operator[](int64_t i) const { return p[i]; }
    int64_t size() const { return n; }
    T* data() const { return p; }
};
template <class T> static cpl_raw<T> cpl_clone(const cpl_raw<T>& r) {
    cpl_raw<T> c(r.n, nullptr);
    if constexpr (cpl_plain<T>::value) { if (r.n) memcpy((void*)c.p, (const void*)r.p, (size_t)r.n * sizeof(T)); }
    else for (int64_t i = 0; i < r.n; i++) c.p[i] = cpl_clone(r.p[i]);
    return c;
}
template <class T> static void cpl_drop(cpl_raw<T>& r) { if constexpr (!cpl_plain<T>::value) for (int64_t i = 0; i < r.n; i++) cpl_drop(r.p[i]); delete[] r.p; r = {}; }
"##,
    ),
    (
        &["cpl_lent"],
        r##"// A lent value: its owner's bits, which it never copies or releases (`cpl_clone` and `cpl_drop`
// have no case of their own for it).
template <class T> struct cpl_lent { T v; };
"##,
    ),
    (
        &["cpl_take"],
        r##"template <class T> static T cpl_take(T& x) { return std::exchange(x, {}); }
"##,
    ),
    (
        &["cpl_exit"],
        r##"template <class F> struct cpl_exit { F f; ~cpl_exit() { f(); } };
template <class F> cpl_exit(F) -> cpl_exit<F>;
"##,
    ),
    (
        &["cpl_release"],
        r##"template <class... T> static auto cpl_release(T&... xs) {
    return cpl_exit{[&] { (cpl_drop(xs), ...); }};
}
"##,
    ),
];

/// Cells are reached after the operation table checks the index. Reads and
/// takes share the same reference. Writes own their argument before dropping
/// the previous cell, even if evaluating it read from the same storage.
const CELLS: Rows = &[
    (
        &["cpl_store"],
        r##"template <class T> static void cpl_store(T& cell, const T& x) { cell = x; }
"##,
    ),
    (
        &["cpl_cell"],
        r##"template <class T> static T& cpl_cell(const cpl_raw<T>& r, int64_t k) {
    return r[cpl_read_cell(k, r.size())];
}
"##,
    ),
    (
        &["cpl_take_cell"],
        r##"template <class T> static T cpl_take_cell(cpl_raw<T>& r, int64_t k) {
    T& c = cpl_cell(r, k);
    if constexpr (cpl_plain<T>::value) return c;
    else return cpl_take(c);
}
"##,
    ),
    (
        &["cpl_set"],
        r##"template <class T, class X> static cpl_unit cpl_set(cpl_raw<T>& r, int64_t k, X x) {
    T& c = r[cpl_write_cell(k, r.size())];
    cpl_drop(c);
    c = x;
    return {};
}
"##,
    ),
];

/// GLUE: only event emission writes to the trace buffer. The trap,
/// stack handler and normal exit also flush it in programs without events.
const TRACE: Rows = &[
    (
        &["cpl_tb", "cpl_tn"],
        r##"static char cpl_tb[1 << 16]; static size_t cpl_tn = 0;
"##,
    ),
    (
        &["cpl_tflush"],
        r##"static void cpl_tflush() { if (cpl_tn && write(2, cpl_tb, cpl_tn)) {} cpl_tn = 0; }
"##,
    ),
    (
        &["cpl_tput"],
        r##"static void cpl_tput(const char* p, size_t n) { if (cpl_tn + n > sizeof cpl_tb) cpl_tflush(); if (n > sizeof cpl_tb) { if (write(2, p, n)) {} } else { memcpy(cpl_tb + cpl_tn, p, n); cpl_tn += n; } }
"##,
    ),
];

const NO_TRACE: Rows = &[(&["cpl_tflush"], "static void cpl_tflush() {}\n")];

/// GLUE: Under ASan a trap is an ordinary call (`CPL_NORETURN`): ASan
/// clears the whole stack before a noreturn call and warns on stderr past 64 MB of it, as the
/// run's host stack is. `CPL_L` heads a fn no call comes back to (`run::Stack::checked`), so
/// g++ inlines it where it fits, as it does `at` and `get` into a loop.
const TRAP: Rows = &[
    (
        &["cpl_at", "cpl_capture"],
        r##"// The innermost line of the user's file that is running (`ir::Site`).
static int cpl_at = 0; static std::string* cpl_capture = nullptr;
"##,
    ),
    (
        &["CPL_NORETURN"],
        r##"#ifdef __SANITIZE_ADDRESS__
#define CPL_NORETURN __attribute__((noipa, no_sanitize_address))
#else
#define CPL_NORETURN [[noreturn]]
#endif
"##,
    ),
    (
        &["CPL_L"],
        r##"#define CPL_L static inline
"##,
    ),
    (
        &["cpl_trap"],
        r##"CPL_NORETURN static void cpl_trap(const char* code, const char* msg) {
    fflush(stdout); cpl_tflush();
    fprintf(stderr, "trap: %s: line %d: %s\n", code, cpl_at, msg);
    exit(3);
}
"##,
    ),
];

/// GLUE: a fault's trap, the stack's count and its guard, after the trap table
/// `ops::cpp_trap_pieces` writes.
/// `cpl_segv` runs uninstrumented: ASan would warn that its `_exit` leaves from the signal stack.
/// `cpl_sp` is the stack words the calls running take (`run::Stack`); a `cpl_frame` gives its
/// call's words back as it leaves. The alternate signal stack and ASan hook belong to
/// the POSIX stack guard. MinGW has neither sigaltstack nor sigaction.
const STACK: Rows = &[
    (
        &["cpl_fail"],
        r##"CPL_NORETURN static void cpl_fail(const char* const* fault) { cpl_trap(fault[0], fault[1]); }
"##,
    ),
    (
        &["cpl_sp"],
        r##"static uint64_t cpl_sp = 0;
"##,
    ),
    (
        &["cpl_frame"],
        r##"struct cpl_frame { uint64_t was; ~cpl_frame() { cpl_sp = was; } };
"##,
    ),
    (
        &[
            "cpl_guard_stack",
            "cpl_overflow_line",
            "cpl_altstack",
            "cpl_segv",
            "__asan_default_options",
        ],
        r##"#ifndef _WIN32
static char cpl_altstack[1 << 16];
static char cpl_overflow_line[sizeof CPL_HOST_OVERFLOW + 40];
__attribute__((no_sanitize_address)) static void cpl_segv(int) {
    // Flush prior events first. Send the preformatted line directly to stderr.
    cpl_tflush();
    if (write(2, cpl_overflow_line, strlen(cpl_overflow_line))) {}
    _exit(CPL_HOST_OVERFLOW_EXIT);
}
#ifdef __SANITIZE_ADDRESS__
extern "C" const char* __asan_default_options() { return "handle_segv=0:handle_sigbus=0:use_sigaltstack=0"; }
#endif
static void cpl_guard_stack(uint64_t got) {
    // Format before installing the handler. Each uint64_t takes at most 20 digits.
    snprintf(cpl_overflow_line, sizeof cpl_overflow_line, CPL_HOST_OVERFLOW,
             (unsigned long long)(got >> 20), (unsigned long long)(CPL_HOST_TRIES[0] >> 20));
    stack_t ss; ss.ss_sp = cpl_altstack; ss.ss_size = sizeof cpl_altstack; ss.ss_flags = 0;
    sigaltstack(&ss, nullptr);
    struct sigaction sa; memset(&sa, 0, sizeof sa); sa.sa_handler = cpl_segv; sa.sa_flags = SA_ONSTACK;
    sigaction(SIGSEGV, &sa, nullptr); sigaction(SIGBUS, &sa, nullptr);
}
#endif
"##,
    ),
];

/// GLUE: stdin, filled as the program asks for it.
const INPUT: Rows = &[
    (
        &["cpl_fill"],
        r##"// Whether byte `j` past the read position of the input reads take (`ops::CPP_INPUT`) is in,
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
"##,
    ),
    (
        &["cpl_args"],
        r##"// Given a file, a run reads the hidden test from it and its peer, the solution, on stdin (R06.4.3).
static void cpl_args(int argc, char** argv) { if (argc > 1) { FILE* f = fopen(argv[1], "rb"); cpl_inputs[0].fd = f ? fileno(f) : -1; cpl_inputs[0].peer = &cpl_inputs[1]; cpl_inputs[1].peer = cpl_inputs; } }
"##,
    ),
];

/// GLUE: a generator's thunk.
const THUNK: Rows = &[(
    &["cpl_body"],
    r##"// The caller's code handed to a generator or lender that calls itself: two words, not owning.
// The callback temporary lives through the full call, including recursion.
// It changes the caller's locals by reference and has a const call operator.
template <class T> struct cpl_body {
    const void* env;
    int (*fn)(const void*, T);
    template <class L> cpl_body(const L& l) : env(&l), fn([](const void* e, T x) -> int { return (*static_cast<const L*>(e))(static_cast<T>(x)); }) {}
    int operator()(T x) const { return fn(env, static_cast<T>(x)); }
};
"##,
)];

/// The runtime's pieces in the order C++ needs them: each before the first that uses it.
pub(crate) fn pieces(limits: &Limits, trace: bool) -> Vec<Piece> {
    let rows = |t: Rows| {
        t.iter()
            .map(|(d, text)| Piece::new(d, *text))
            .collect::<Vec<_>>()
    };
    let named = |ps: Vec<(String, String)>| ps.into_iter().map(|(n, t)| Piece::new(&[&n], t));
    let mut out = vec![Piece::new(&[], INCLUDES)];
    out.extend(rows(RAW));
    // `Unit` is laid out as nothing (`Shape::Zero`), as a struct with no parts is.
    out.push(Piece::new(&["cpl_unit"], no_parts("cpl_unit") + "\n"));
    // A Bool cell is a struct of its one Bool, as `std::vector<bool>` packs bits so its cells
    // could not be lent as `bool&`.
    let cell = with_parts(BOOL_CELL, &["bool f0;".to_string()]);
    out.push(Piece::new(&[BOOL_CELL], cell + "\n"));
    out.extend(rows(if trace { TRACE } else { NO_TRACE }));
    out.extend(rows(TRAP));
    out.extend(memory(limits));
    out.extend(named(ops::cpp_trap_pieces()));
    out.push(Piece::new(
        &["cpl_rand_state", "cpl_rand_word"],
        ops::cpp_rand(),
    ));
    out.extend(rows(STACK));
    out.extend(named(ops::cpp_runtime_pieces()));
    out.extend(rows(CELLS));
    let input = ["cpl_input", "cpl_inputs", "cpl_in"];
    out.push(Piece::new(&input, ops::CPP_INPUT));
    out.extend(rows(INPUT));
    out.extend(rows(THUNK));
    out
}

/// The run's limits as the C++ reads them: memory, stack words, and the host stacks it tries.
fn memory(limits: &Limits) -> Vec<Piece> {
    let refused = HostFailure::Refused;
    let host = |asan: bool| {
        let tries = limits.host_tries(asan);
        let sizes: Vec<String> = tries.iter().map(|n| format!("{n}ULL")).collect();
        format!(
            "static const uint64_t CPL_HOST_TRIES[] = {{{}}};\n",
            sizes.join(", ")
        )
    };
    let hosts = format!(
        "#ifdef __SANITIZE_ADDRESS__\n{}#else\n{}#endif\n",
        host(true),
        host(false)
    );
    let refused_line = format!("{}: {} MB\n", refused.line(), limits.stack >> 20);
    vec![
        Piece::new(
            &["CPL_MEMORY"],
            format!("static const int64_t CPL_MEMORY = {}LL;\n", limits.memory),
        ),
        Piece::new(
            &["CPL_STACK_ROOM"],
            format!("static const uint64_t CPL_STACK_ROOM = {}ULL;\n", limits.stack_words()),
        ),
        Piece::new(&["CPL_HOST_TRIES"], hosts),
        Piece::new(
            &["CPL_HOST_OVERFLOW"],
            format!(
                "static const char CPL_HOST_OVERFLOW[] = \"{}: the run got %llu MB of the %llu MB of host stack it wanted (not R0601)\\n\";\n",
                HostFailure::Overflow.line()
            ),
        ),
        Piece::new(
            &["CPL_HOST_REFUSED", "CPL_HOST_REFUSED_EXIT"],
            format!(
                "static const char* const CPL_HOST_REFUSED = {refused_line:?}; static const int CPL_HOST_REFUSED_EXIT = {};\n",
                refused.exit()
            ),
        ),
        Piece::new(
            &["CPL_HOST_OVERFLOW_EXIT"],
            format!("static const int CPL_HOST_OVERFLOW_EXIT = {};\n", HostFailure::Overflow.exit()),
        ),
    ]
}

/// The whole runtime, every piece: what the runtime's own tests compile.
#[cfg(test)]
pub(crate) fn runtime(limits: &Limits) -> String {
    pieces(limits, true).into_iter().map(|p| p.text).collect()
}

/// The hand-written pieces' text, but the value runtime's.
#[cfg(test)]
pub(crate) fn glue_text() -> Vec<&'static str> {
    // Not `RAW`: the value runtime, which `tests::no_glue_line_computes_a_value` keeps apart.
    let tables = [TRACE, NO_TRACE, TRAP, STACK, INPUT, THUNK];
    let rows = tables.iter().flat_map(|t| t.iter().map(|(_, text)| *text));
    std::iter::once(INCLUDES).chain(rows).collect()
}

/// A struct with no parts: one laid out as a word or nothing (`Shape::Zero`).
pub(crate) fn no_parts(n: &str) -> String {
    format!("struct {n} {{ }};")
}

/// A struct of `fs`, its parts in the layout table's order.
pub(crate) fn with_parts(n: &str, fs: &[String]) -> String {
    format!("struct {n} {{ {} }};", fs.join(" "))
}
