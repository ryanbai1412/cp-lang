//! The file: the program's parts as tokens, the runtime pieces they reach, one spelling for
//! all of it, then the text in the style asked for.
use super::*;

/// What a judge file says about itself, above the source it was built from.
pub(crate) const NOTE: &str = "\
Original CP Lang source below. The generated C++ is compact for judge limits.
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
        Output::default(),
    )
}

/// Judge directives apply independently of release-only optimizations.
#[derive(Default)]
pub struct Output {
    pragmas: String,
    stack: HostStack,
    pub release: Option<Release>,
}

#[derive(Default, Clone, Copy)]
pub(crate) enum HostStack {
    #[default]
    Automatic,
    Main,
    Thread(u64),
}

impl Output {
    pub fn judge(pragmas: String, thread_stack: Option<u64>) -> Self {
        Self {
            pragmas,
            stack: thread_stack.map_or(HostStack::Main, HostStack::Thread),
            release: None,
        }
    }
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
    output: Output,
) -> Vec<(String, String)> {
    let render = |hints, settings, fold| {
        let (types, mut out) = sections(p, funcs, lines, stack, hints, settings, fold);
        let entry = if matches!(output.stack, HostStack::Main) {
            MAIN_ENTRY
        } else {
            ENTRY
        };
        out.last_mut().unwrap().1.push(entry);
        print_parts(types, out, limits, style, &output)
    };
    let Some(settings) = output.release.as_ref() else {
        return render(false, None, false);
    };
    let bytes =
        |parts: &[(String, String)]| parts.iter().map(|(_, text)| text.len()).sum::<usize>();
    let mut best = render(true, Some(settings), false);
    if bytes(&best) <= settings.budget {
        return best;
    }
    let mut alternatives = vec![
        (true, Some(settings), true),
        (false, Some(settings), false),
        (false, Some(settings), true),
    ];
    if !settings.write_only.is_empty() {
        alternatives.extend([
            (true, None, false),
            (false, None, false),
            (true, None, true),
            (false, None, true),
        ]);
    }
    for (hints, storage, fold) in alternatives {
        let candidate = render(hints, storage, fold);
        if bytes(&candidate) <= settings.budget {
            return candidate;
        }
        if bytes(&candidate) < bytes(&best) {
            best = candidate;
        }
    }
    best
}

/// Once a judge file exceeds its budget, share identical generated functions.
/// Definitions are in call postorder, so rewriting calls to earlier definitions
/// also exposes identical callers. Keep prototypes and cycles intact.
fn share_definitions(parts: &mut [(String, C)], calls: &cpl_ir::run::CallOrder, main: usize) {
    let mut aliases = BTreeMap::new();
    let mut definitions = BTreeMap::new();
    for (&id, (_, part)) in calls.postorder.iter().zip(parts.iter_mut()) {
        for token in &mut part.0 {
            if let Tok::Name(Name::Fn(callee)) = token {
                if let Some(&other) = aliases.get(callee) {
                    *callee = other;
                }
            }
        }
        if id == main || calls.recursive[id] {
            continue;
        }
        // Ignore only the source comment and the declared name. The key
        // includes the full signature, frame guard and any source sites.
        let Some(at) = part.0.iter().position(|t| *t == Tok::Name(Name::Fn(id))) else {
            continue;
        };
        let key = (&part.0[1..at], &part.0[at + 1..]);
        let first = *definitions.entry(key).or_insert(id);
        if first != id {
            aliases.insert(id, first);
        }
    }
    for (&id, (_, part)) in calls.postorder.iter().zip(parts) {
        if aliases.contains_key(&id) {
            part.0.clear();
        }
    }
}

fn print_parts(
    mut types: Vec<C>,
    mut out: Vec<(String, C)>,
    limits: &Limits,
    style: Style,
    output: &Output,
) -> Vec<(String, String)> {
    // Keep each type and its helpers separate until repeated definitions
    // have been factored. The size report still counts them all as types.
    let program: Vec<_> = types.iter().chain(out.iter().map(|(_, c)| c)).collect();
    let mut runtime = glue::runtime(limits, &program, output.stack);
    let mut parts: Vec<_> = std::iter::once(&mut runtime)
        .chain(types.iter_mut())
        .chain(out.iter_mut().map(|(_, c)| c))
        .collect();
    let spelling = tokens::prepare(&mut parts, style);
    // The macros go after the headers, which must not see them, and before any use.
    let heads = (runtime.0.iter())
        .take_while(|t| matches!(t, Tok::Pre(_) | Tok::Nl))
        .count();
    let mut directives = C::from(output.pragmas.as_str());
    directives.0.extend(spelling.defines().0);
    runtime.0.splice(heads..heads, directives.0);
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
    fold: bool,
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
    if fold {
        share_definitions(&mut out[1..], &e.calls, p.main);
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

    out.push(("main".to_string(), s));
    (types, out)
}

const MAIN_ENTRY: &str = r#"
int main(int argc, char** argv) {
    if (argc > 1) cpl_args(argv[1]);
    cpl_main();
    return 0;
}
"#;

const ENTRY: &str = r#"
int main(int argc, char** argv) {
    if (argc > 1) cpl_args(argv[1]);
#ifdef _WIN32
    cpl_main();
    return 0;
#else
    pthread_attr_t a;
    pthread_t t;
    pthread_attr_init(&a);
    for (auto size : CPL_HOST_TRIES) {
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

#[test]
fn identical_helpers_share_callers_but_distinct_signatures_survive() {
    let calls = cpl_ir::run::CallOrder {
        postorder: (0..6).collect(),
        forward: BTreeSet::new(),
        recursive: vec![false; 6],
    };
    let helper = |id, body: C| {
        let mut part = C(vec![Tok::Comment(format!("helper {id}"))]);
        part.push(c!("int {}() {{ return {}; }}", Name::Fn(id), body));
        (String::new(), part)
    };
    let mut parts = [
        helper(0, c!("1")),
        helper(1, c!("1")),
        helper(2, c!("{}()", Name::Fn(0))),
        helper(3, c!("{}()", Name::Fn(1))),
        helper(4, c!("1")),
        helper(5, c!("{}()", Name::Fn(3))),
    ];
    parts[4].1 .0[1] = Tok::Word("long".into());
    share_definitions(&mut parts, &calls, 5);
    let bodies = parts.map(|(_, body)| body.0);
    assert_eq!(
        bodies.each_ref().map(Vec::is_empty),
        [false, true, false, true, false, false]
    );
    assert!(bodies[5].contains(&Tok::Name(Name::Fn(2))));
}
