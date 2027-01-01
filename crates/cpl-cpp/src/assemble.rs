//! The file: the program's parts as tokens, the runtime pieces they reach, one spelling for
//! all of it, then the text in the style asked for.
use super::*;

/// What a judge file says about itself, above the source it was built from.
pub(crate) const NOTE: &str = "\
CP Lang is a language purpose-built for competitive programming.

The original source is below. The C++ that follows has been minified
to fit within submission size limits.
";

/// The file a judge takes: `NOTE` and the CP Lang `source` it was built from, as a comment,
/// then `cpp`. Judges refuse code that hides where it came from, so the source is never
/// dropped; a `*/` in it is broken up so the comment ends where it should.
pub fn headed(source: &str, cpp: &str, version: &str) -> String {
    let body = source.replace("*/", "* /");
    let nl = if body.ends_with('\n') || body.is_empty() {
        ""
    } else {
        "\n"
    };
    format!(
        "/*\nCompiled by CP Lang v{version} (https://cp-lang.org)\n\n{NOTE}\n{body}{nl}*/\n{cpp}"
    )
}

pub fn emit(
    p: &Program,
    funcs: &[Func<CTy>],
    lines: &[u32],
    limits: &Limits,
    style: Style,
) -> String {
    parts(p, funcs, lines, limits, style)
        .into_iter()
        .map(|(_, text)| text)
        .collect()
}

/// The C++ `emit` prints, in its order, cut into named parts: `runtime`, `types`, `globals`,
/// `prototypes`, one `fn NAME` per fn, and `main`.
pub fn parts(
    p: &Program,
    funcs: &[Func<CTy>],
    lines: &[u32],
    limits: &Limits,
    style: Style,
) -> Vec<(String, String)> {
    parts_with_stack(
        p,
        funcs,
        lines,
        limits,
        style,
        &cpl_ir::run::Stack::new(p, *limits),
        None,
    )
}

pub struct Release {
    pub budget: usize,
    /// Raw representations whose cells can never be observed.
    pub write_only: BTreeSet<CTy>,
}

/// Try the faster renderings first. Both a constant subscript and an
/// inline hint can disrupt macro factoring. Compare actual printed sizes
/// and retain the smallest output if every rendering exceeds the limit.
pub fn parts_with_stack(
    p: &Program,
    funcs: &[Func<CTy>],
    lines: &[u32],
    limits: &Limits,
    style: Style,
    stack: &cpl_ir::run::Stack,
    release: Option<Release>,
) -> Vec<(String, String)> {
    let render = |hints, settings| {
        let (types, out) = sections(p, funcs, lines, stack, hints, settings);
        print_parts(types, out, limits, style)
    };
    let Some(settings) = release.as_ref() else {
        return render(false, None);
    };
    let bytes =
        |parts: &[(String, String)]| parts.iter().map(|(_, text)| text.len()).sum::<usize>();
    let mut best = render(true, Some(settings));
    if bytes(&best) <= settings.budget {
        return best;
    }
    let mut alternatives = vec![(false, Some(settings))];
    if !settings.write_only.is_empty() {
        alternatives.extend([(true, None), (false, None)]);
    }
    for (hints, storage) in alternatives {
        let candidate = render(hints, storage);
        if bytes(&candidate) <= settings.budget {
            return candidate;
        }
        if bytes(&candidate) < bytes(&best) {
            best = candidate;
        }
    }
    best
}

fn print_parts(
    mut types: Vec<C>,
    mut out: Vec<(String, C)>,
    limits: &Limits,
    style: Style,
) -> Vec<(String, String)> {
    // Keep each type and its helpers separate until repeated definitions
    // have been factored. The size report still counts them all as types.
    let program: Vec<_> = types.iter().chain(out.iter().map(|(_, c)| c)).collect();
    let mut runtime = glue::runtime(limits, &program);
    let mut parts: Vec<_> = std::iter::once(&mut runtime)
        .chain(types.iter_mut())
        .chain(out.iter_mut().map(|(_, c)| c))
        .collect();
    let spelling = tokens::prepare(&mut parts, style);
    // The macros go after the headers, which must not see them, and before any use.
    let heads = (runtime.0.iter())
        .take_while(|t| matches!(t, Tok::Pre(_) | Tok::Nl))
        .count();
    runtime.0.splice(heads..heads, spelling.defines().0);
    let types = C(types.into_iter().flat_map(|c| c.0).collect());
    out.insert(0, ("types".to_string(), types));
    out.insert(0, ("runtime".to_string(), runtime));
    let mut column = 0;
    (out.iter())
        .map(|(n, c)| (n.clone(), tokens::print(c, style, &spelling, &mut column)))
        .collect()
}

/// The program's own C++, by part, as tokens: everything but the runtime.
fn sections(
    p: &Program,
    funcs: &[Func<CTy>],
    lines: &[u32],
    stack: &cpl_ir::run::Stack,
    hints: bool,
    release: Option<&Release>,
) -> (Vec<C>, Vec<(String, C)>) {
    let mut e = Emit::new(p, funcs, lines);
    if let Some(r) = release {
        e.write_only.clone_from(&r.write_only);
    }
    let mut types = values::type_defs(&mut e);
    values::glue(&mut e, &mut types);
    let mut out = Vec::new();
    let mut s = C::default();
    // Give prototypes and definitions internal linkage together. Keep the
    // platform entry point outside: C++ requires main in global scope.
    stmt!(s, "namespace {{");
    e.tail = regions::tail_lenders(funcs, stack, &e.calls.recursive);
    // A definition doubles as its declaration. Only calls back up a cycle need a prototype.
    for &i in &e.calls.forward {
        stmt!(s, "{};", e.sig(i, &funcs[i]));
    }
    out.push(("prototypes".to_string(), std::mem::take(&mut s)));
    for &i in &e.calls.postorder {
        let f = &funcs[i];
        out.push((format!("fn {}", f.name), e.func(i, f, stack, hints)));
    }
    // Localization and unreachable functions can leave unused slots in
    // Program::globals. Only the printed bodies can reference a global.
    let globals = values::global_decls(&e, out.iter().map(|(_, body)| body));
    out.insert(0, ("globals".to_string(), globals));
    // Both entry points use the same counted stack. On Windows the judge sets the main
    // thread's stack at link time. On POSIX we request Limits::host_stack on a new thread
    // and install the overflow handler there, before entering the program.
    let base = tokens::text(format!("{}ULL", stack.base()));
    stmt!(
        s,
        "void cpl_main() {{ cpl_sp = {}; {}(); fflush(stdout); cpl_tflush(); }}",
        base,
        Name::Fn(p.main)
    );
    stmt!(s, "}}");
    s.push(ENTRY);
    out.push(("main".to_string(), s));
    (types, out)
}

const ENTRY: &str = r#"
int main(int argc, char** argv) {
    cpl_args(argc, argv);
#ifdef _WIN32
    cpl_main();
    return 0;
#else
    pthread_attr_t a;
    pthread_t t;
    pthread_attr_init(&a);
    for (uint64_t size : CPL_HOST_TRIES) {
        if (pthread_attr_setstacksize(&a, (size_t)size)) continue;
        if (!pthread_create(&t, &a, [](void* arg) -> void* {
            cpl_guard_stack(*static_cast<uint64_t*>(arg));
            cpl_main();
            return nullptr;
        }, &size)) {
            pthread_join(t, nullptr);
            return 0;
        }
    }
    fputs(CPL_HOST_REFUSED, stderr);
    return CPL_HOST_REFUSED_EXIT;
#endif
}
"#;
