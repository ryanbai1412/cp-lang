//! C++ as tokens (cpp-size.md L3): the printer writes tokens, never finished text, so one
//! stream prints as `Readable` or `Compact` and generated names get short spellings at
//! assembly. Templates the printer writes (its own string literals and the runtime's) are
//! lexed here; the program's C++ is never re-read.
use std::collections::{BTreeMap, BTreeSet};

mod patterns;
mod phrases;

/// A name the printer makes up, spelled only at assembly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Name {
    Local(usize),
    Global(usize),
    Fn(usize),
    Struct(usize),
    Closure(usize),
    Union(usize),
    /// Keep the entire typed constant together. The header macro may
    /// paste a suffix onto the number before expanding its argument.
    Int(i64),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tok {
    /// A keyword, a runtime or library name, or a number.
    Word(String),
    Name(Name),
    /// An operator or punctuator.
    Punct(String),
    /// A string or character literal, as written.
    Lit(String),
    /// A whole preprocessor line, without its newline.
    Pre(String),
    /// Where a statement's line ends: a newline in `Readable`, nothing in `Compact`.
    Nl,
    /// A line comment, printed only `Readable`.
    Comment(String),
}

/// `text` as tokens: comments and spaces dropped, literals and `#` lines kept whole.
pub(crate) fn lex(text: &str) -> Vec<Tok> {
    let b = text.as_bytes();
    let (mut out, mut i, mut line_start) = (Vec::new(), 0, true);
    while i < b.len() {
        let c = b[i];
        let start = i;
        if c == b'\n' {
            if !line_start {
                out.push(Tok::Nl);
            }
            line_start = true;
            i += 1;
            continue;
        }
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'#' && line_start {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            out.push(Tok::Pre(text[start..i].trim_end().to_string()));
            continue;
        }
        if text[i..].starts_with("//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if text[i..].starts_with("/*") {
            i += text[i + 2..].find("*/").map_or(b.len() - i, |n| n + 4);
            continue;
        }
        line_start = false;
        if c == b'"' || c == b'\'' {
            i += 1;
            while i < b.len() && b[i] != c {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(b.len());
            out.push(Tok::Lit(text[start..i].to_string()));
        } else if word(c) {
            let number = c.is_ascii_digit();
            while i < b.len() && (word(b[i]) || (number && b[i] == b'.')) {
                let exp = number && matches!(b[i], b'e' | b'E' | b'p' | b'P');
                i += if exp && matches!(b.get(i + 1), Some(b'+' | b'-')) {
                    2
                } else {
                    1
                };
            }
            out.push(Tok::Word(text[start..i].to_string()));
        } else {
            let n = PUNCTS
                .iter()
                .find(|p| text[i..].starts_with(**p))
                .map_or(1, |p| p.len());
            i += n;
            out.push(Tok::Punct(text[start..i].to_string()));
        }
    }
    out
}

fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Multi-byte punctuators, longest first.
const PUNCTS: [&str; 22] = [
    "<<=", ">>=", "...", "->", "::", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||",
    "+=", "-=", "*=", "/=", "%=", "&=", "|=",
];

/// C++ the printer is building: tokens, never text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct C(pub Vec<Tok>);

impl C {
    pub(crate) fn push(&mut self, c: impl Into<C>) {
        self.0.extend(c.into().0);
    }
}

impl From<Name> for C {
    fn from(n: Name) -> C {
        C(vec![Tok::Name(n)])
    }
}

/// A template the printer wrote: lexed, not quoted.
impl From<&str> for C {
    fn from(t: &str) -> C {
        C(lex(t))
    }
}

impl From<&C> for C {
    fn from(c: &C) -> C {
        c.clone()
    }
}

/// `template` lexed, each `{}` in it replaced by the next argument's tokens; `{{` and `}}`
/// are braces, as in `format!`.
pub(crate) fn fill(template: &str, args: Vec<C>) -> C {
    let (mut out, mut text) = (C::default(), String::new());
    let mut args = args.into_iter();
    let mut rest = template;
    while let Some(c) = rest.chars().next() {
        let two = rest.get(..2);
        if two == Some("{}") {
            out.push(text.as_str());
            text.clear();
            out.push(args.next().expect("a `{}` with no argument"));
        } else if matches!(two, Some("{{" | "}}")) {
            text.push(c);
        } else {
            text.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        rest = &rest[2..];
    }
    out.push(text.as_str());
    assert!(args.next().is_none(), "more arguments than `{{}}`s");
    out
}

/// `c!("template {} ..", a, b)`: C++ tokens from a template and the tokens filling it.
macro_rules! c {
    ($t:literal $(, $a:expr)* $(,)?) => {
        $crate::tokens::fill($t, vec![$($crate::tokens::C::from($a)),*])
    };
}
pub(crate) use c;

/// An op's C++ template (`cpl_ir::ops::cpp_text`) lexed, each hole (`$0`, `$*`, `$T`, `$<0`,
/// ...) replaced by `hole`'s tokens for its name.
pub(crate) fn fill_holes(template: &str, hole: &dyn Fn(&str) -> C) -> C {
    let mut out = C::default();
    let mut rest = template;
    while let Some(at) = rest.find('$') {
        out.push(&rest[..at]);
        let after = &rest[at + 1..];
        let n = if after.starts_with('<') { 2 } else { 1 };
        out.push(hole(&after[..n.min(after.len())]));
        rest = &after[n.min(after.len())..];
    }
    out.push(rest);
    out
}

/// `x` printed, then lexed: a number, a generated label or a quoted literal.
pub(crate) fn text(x: impl std::fmt::Display) -> C {
    C(lex(&x.to_string()))
}

/// Three octal digits end an escape even before another digit. Split
/// long strings into adjacent literals so the printer can wrap between them.
pub(crate) fn literal(value: &str) -> C {
    use std::fmt::Write;
    let mut out = C::default();
    let mut lit = String::from("\"");
    for b in value.bytes() {
        if lit.len() >= COMPACT_WIDTH / 2 {
            lit.push('"');
            out.0.push(Tok::Lit(lit));
            lit = String::from("\"");
        }
        match b {
            b'"' => lit.push_str("\\\""),
            b'\\' => lit.push_str("\\\\"),
            b'\n' => lit.push_str("\\n"),
            b' '..=b'~' => lit.push(char::from(b)),
            0..=31 | 127..=255 => write!(lit, "\\{b:03o}").unwrap(),
        }
    }
    lit.push('"');
    out.0.push(Tok::Lit(lit));
    out
}

/// `xs` with `sep` between each two.
pub(crate) fn joined(xs: &[C], sep: &str) -> C {
    let mut out = C::default();
    for (k, x) in xs.iter().enumerate() {
        if k > 0 {
            out.push(sep);
        }
        out.push(x);
    }
    out
}

/// How a file's names are spelled. External words and repeated integer constants
/// use macros. Private runtime names can be shortened directly.
#[derive(Default)]
pub(crate) struct Spelling {
    names: BTreeMap<Name, String>,
    words: BTreeMap<String, String>,
    macros: BTreeMap<String, String>,
}

impl Spelling {
    /// Return whether this symbol used up the proposed short spelling.
    fn name(&mut self, name: Name, short: String, uses: usize) -> bool {
        if let Name::Int(i) = name {
            let prefix = self.words.get("INT64_C").map_or("INT64_C", String::as_str);
            let literal = integer(i, prefix);
            if !self.alias(&short, &literal, uses) {
                self.names.insert(name, literal);
                return false;
            }
        }
        self.names.insert(name, short);
        true
    }

    fn word(&mut self, word: &str, short: String, uses: usize, in_directive: bool) -> bool {
        // Directives print verbatim. Even private names there need aliases.
        let private = (word.starts_with("cpl_") || word.starts_with("CPL_")) && !in_directive;
        if !private && !self.alias(&short, word, uses) {
            return false;
        }
        self.words.insert(word.to_string(), short);
        true
    }

    /// Include the definition and its newline in the cost of an alias.
    fn alias(&mut self, short: &str, body: &str, uses: usize) -> bool {
        let cost = "#define  \n".len() + short.len() + body.len();
        if uses * body.len().saturating_sub(short.len()) <= cost {
            return false;
        }
        self.macros.insert(short.to_string(), body.to_string());
        true
    }

    /// The `#define` lines that make each macro mean the word it stands for.
    pub(crate) fn defines(&self) -> C {
        let lines = self
            .macros
            .iter()
            .map(|(m, w)| Tok::Pre(format!("#define {m} {w}")));
        C(lines.collect())
    }
}

/// Single letters already taken outside generated functions (often runtime
/// parameters) can name locals too. Exclude every word that appears in
/// any part with locals, including template parameters, and all directives.
fn local_letters<'a>(
    parts: &[&mut C],
    taken: &'a BTreeSet<String>,
    directives: &BTreeSet<String>,
) -> BTreeSet<&'a String> {
    let mut letters = taken
        .iter()
        .filter(|s| {
            s.len() == 1 && s.as_bytes()[0].is_ascii_alphabetic() && !directives.contains(*s)
        })
        .collect::<BTreeSet<_>>();
    for part in parts {
        if part
            .0
            .iter()
            .any(|t| matches!(t, Tok::Name(Name::Local(_))))
        {
            for token in &part.0 {
                if let Tok::Word(w) = token {
                    letters.remove(w);
                }
            }
        }
    }
    letters
}

/// Each `Name` in `parts` spelled for `style`: `Readable` as the printer's symbols (`l3`, `f12`,
/// `S4`), `Compact` as the shortest identifiers free in the file, the most used first. In
/// `Compact` a word (a keyword or library name) the file says often enough gets a
/// macro too: only where its uses save more than its `#define` line costs.
/// Repeated definitions can then share a macro, using the remaining free names.
pub(crate) fn prepare(parts: &mut [&mut C], style: Style) -> Spelling {
    let mut uses: BTreeMap<Name, usize> = BTreeMap::new();
    let mut words: BTreeMap<&str, usize> = BTreeMap::new();
    let mut directives = BTreeSet::new();
    let mut taken: BTreeSet<String> = KEYWORDS.iter().map(|k| k.to_string()).collect();
    for t in parts.iter().flat_map(|c| &c.0) {
        match t {
            Tok::Name(n) => {
                *uses.entry(*n).or_default() += 1;
                if matches!(n, Name::Int(i) if *i != i64::MIN) {
                    *words.entry("INT64_C").or_default() += 1;
                }
            }
            Tok::Word(w) => {
                taken.insert(w.clone());
                *words.entry(w).or_default() += 1;
            }
            // A macro's name and body are names too.
            Tok::Pre(p) => {
                for t in lex(&p[1..]) {
                    if let Tok::Word(w) = t {
                        directives.insert(w);
                    }
                }
            }
            Tok::Punct(_) | Tok::Lit(_) | Tok::Nl | Tok::Comment(_) => {}
        }
    }
    if style == Style::Readable {
        let names = uses.into_keys().map(|n| (n, symbol(n))).collect();
        return Spelling {
            names,
            ..Spelling::default()
        };
    }
    // The most used first; a name always gets the next free spelling, a word only if it pays.
    let ident = |w: &&str| {
        w.bytes()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
    };
    let names = uses.iter().map(|(n, k)| (*k, Some(*n), ""));
    let words = (words.into_iter().filter(|(w, _)| ident(w))).map(|(w, k)| (k, None, w));
    let mut by_use: Vec<(usize, Option<Name>, &str)> = names.chain(words).collect();
    by_use.sort_by(|a, b| {
        (b.0, b.1.is_some())
            .cmp(&(a.0, a.1.is_some()))
            .then(a.cmp(b))
    });
    let mut local = local_letters(parts, &taken, &directives).into_iter();
    let mut free = (0..)
        .map(short)
        .filter(|s| !taken.contains(s) && !directives.contains(s))
        .peekable();
    let mut out = Spelling::default();
    for (k, n, w) in by_use {
        if let Some(n @ Name::Local(_)) = n {
            if let Some(s) = local.next() {
                out.names.insert(n, s.clone());
                continue;
            }
        }
        let Some(s) = free.peek().cloned() else {
            break;
        };
        let used = match n {
            Some(name) => out.name(name, s, k),
            None => out.word(w, s, k, directives.contains(w)),
        };
        if used {
            free.next();
        }
    }
    let shared = patterns::share(parts, &out, &mut free);
    phrases::share(parts, &shared, &mut out, free);
    out
}

fn integer(i: i64, prefix: &str) -> String {
    if i == i64::MIN {
        "INT64_MIN".to_string()
    } else {
        format!("{prefix}({i})")
    }
}

/// `n`'s symbol: what `Readable` prints.
fn symbol(n: Name) -> String {
    match n {
        Name::Local(i) => format!("l{i}"),
        Name::Global(i) => format!("g{i}"),
        Name::Fn(i) => format!("f{i}"),
        Name::Struct(i) => format!("S{i}"),
        Name::Closure(i) => format!("C{i}"),
        Name::Union(i) => format!("U{i}"),
        Name::Int(i) => integer(i, "INT64_C"),
    }
}

/// The `k`th identifier by length, then order: `a`..`Z`, then `aa`, `ab`, ...
fn short(mut k: usize) -> String {
    const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const REST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let (mut len, mut count) = (1, FIRST.len());
    while k >= count {
        k -= count;
        len += 1;
        count *= REST.len();
    }
    let mut s = Vec::with_capacity(len);
    for i in (0..len).rev() {
        let base = if i == 0 { FIRST.len() } else { REST.len() };
        s.push(if i == 0 { FIRST } else { REST }[k % base]);
        k /= base;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Words a generated name may not take: C++ keywords, and every identifier of two or three
/// characters that `g++ -E` shows in the runtime's headers and `<cmath>` (g++ 11.4, glibc 2.35),
/// so no global those headers declare, such as `<ctime>`'s `struct tm`, is defined again (a
/// one-letter word there is a parameter, never a global). A name passes four characters only
/// after 52 * 62^3 shorter ones, more than any file a judge takes, so longer words are never at
/// risk.
const KEYWORDS: &[&str] = &[
    "do", "if", "or", "and", "asm", "for", "int", "new", "not", "try", "xor", "auto", "bool",
    "case", "char", "else", "enum", "goto", "long", "this", "true", "void", "j0", "j1", "jn", "y0",
    "y1", "yn", "abs", "div", "exp", "log", "pow", "sin", "cos", "tan", "erf", "fma", "max", "min",
    "std", "puts", "read", "free", "time", "main", "exit", "NULL", "EOF", "ALT", "At", "Bad",
    "EIO", "EXT", "F2", "GCC", "HI", "LO", "Lf", "MSG", "NAN", "OP", "PRM", "STL", "Sum", "UL",
    "UTF", "Use", "an", "arg", "as", "at", "be", "bit", "brk", "bug", "can", "cpu", "cr2", "cs",
    "cwd", "dup", "end", "eof", "eq", "err", "ext", "f32", "f64", "fct", "fd", "ffs", "fld", "fop",
    "fs", "ftw", "get", "gs", "in", "ios", "is", "its", "j0f", "j0l", "j1f", "j1l", "jnf", "jnl",
    "ld", "lld", "llu", "lt", "lu", "m32", "m64", "maj", "msg", "nan", "non", "of", "omp", "one",
    "op", "out", "pmr", "pop", "ptr", "r10", "r11", "r12", "r13", "r14", "r15", "r8", "r9", "rax",
    "rbp", "rbx", "rcx", "rdi", "rdp", "rdx", "rem", "ret", "rip", "rsi", "rsp", "set", "sig",
    "sum", "sv", "swd", "tai", "tbb", "the", "tm", "tmp", "to", "too", "use", "y0f", "y0l", "y1f",
    "y1l", "ynf", "ynl", "zu",
];

/// The C++ text of `c`, its names spelled as `spelling` says.
pub(crate) fn print(c: &C, style: Style, spelling: &Spelling, column: &mut usize) -> String {
    write(&c.0, style, spelling, column, false)
}

/// How a token stream is written out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// One space between tokens, a line per statement, indented: for debugging.
    Readable,
    /// Only the spaces C++ needs: for judges.
    Compact,
}

/// MinGW GCC 10 can crash tracking macro expansions on very long lines. Break between
/// tokens only, carrying the compact column across parts (even short fns add up).
const COMPACT_WIDTH: usize = 2048;

/// Leave room for the separator and, in a macro body, a continuation.
/// Line splicing removes the backslash and newline, so start the next
/// line with a space to keep the two tokens separate.
fn wrap(out: &mut String, column: &mut usize, len: usize, directive: bool) {
    if *column == 0 || *column + len + 1 + usize::from(directive) <= COMPACT_WIDTH {
        return;
    }
    if directive {
        out.push_str("\\\n ");
        *column = 1;
    } else {
        out.push('\n');
        *column = 0;
    }
}

/// Write the tokens as ordinary C++ or as a macro replacement list.
fn write(
    toks: &[Tok],
    style: Style,
    spelling: &Spelling,
    column: &mut usize,
    directive: bool,
) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let (mut last, mut before) = (String::new(), String::new());
    for t in toks {
        let text = match t {
            Tok::Word(w) => spelling.words.get(w).unwrap_or(w).clone(),
            Tok::Punct(w) | Tok::Lit(w) => w.clone(),
            Tok::Name(n) => spelling.names.get(n).cloned().unwrap_or_else(|| symbol(*n)),
            Tok::Nl if style == Style::Readable => {
                out.push('\n');
                out += &"    ".repeat(depth);
                last.clear();
                continue;
            }
            Tok::Nl | Tok::Comment(_) if style == Style::Compact => continue,
            Tok::Comment(c) => {
                out += &format!("// {c}\n");
                out += &"    ".repeat(depth);
                last.clear();
                continue;
            }
            Tok::Nl => continue,
            Tok::Pre(p) => {
                if *column > 0 && !out.ends_with('\n') {
                    out.push('\n');
                }
                out += p;
                out.push('\n');
                *column = 0;
                last.clear();
                continue;
            }
        };
        if text == "}" {
            depth = depth.saturating_sub(1);
            if style == Style::Readable && out.ends_with("    ") && last.is_empty() {
                out.truncate(out.len() - 4);
            }
        }
        if style == Style::Compact {
            wrap(&mut out, column, text.len(), directive);
        }
        if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
            let spaced = matches!(
                last.as_str(),
                "," | ";" | "{" | "=" | "==" | "!=" | "&&" | "||"
            ) || matches!(text.as_str(), "{" | "}" | "=" | "==" | "!=" | "&&" | "||")
                // `T& x`, `T* x`: a declarator after a type.
                || (matches!(last.as_str(), "&" | "*" | "&&")
                    && (before.bytes().last().is_some_and(word) || before == ">")
                    && text.bytes().next().is_some_and(word));
            if (style == Style::Readable && spaced) || joins(&last, &text) {
                out.push(' ');
                *column += 1;
            }
        }
        out += &text;
        *column += text.len();
        depth += usize::from(text == "{");
        before = std::mem::replace(&mut last, text);
    }
    if style == Style::Readable {
        out = out
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
    }
    out
}

/// Whether `a` then `b` with nothing between would lex as something else.
fn joins(a: &str, b: &str) -> bool {
    let (Some(x), Some(y)) = (a.bytes().last(), b.bytes().next()) else {
        return false;
    };
    // A literal then a word is a literal with a suffix; a word then a literal may be its prefix.
    let quote = |c: u8| c == b'"' || c == b'\'';
    if (quote(x) && word(y))
        || (quote(y) && matches!(a, "L" | "u" | "U" | "u8" | "R" | "LR" | "uR" | "UR" | "u8R"))
    {
        return true;
    }
    if word(x) && word(y) {
        return true;
    }
    if word(x) || word(y) {
        // A number takes a following `.`, and `+`/`-` after its `e` or `p`.
        let exp = matches!(x, b'e' | b'E' | b'p' | b'P') && matches!(y, b'+' | b'-');
        return a.as_bytes()[0].is_ascii_digit() && (y == b'.' || exp);
    }
    let two = [x, y];
    let two = std::str::from_utf8(&two).unwrap_or("");
    PUNCTS.iter().any(|p| p.starts_with(two)) || two == "//" || two == "/*" || two == "*/"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compact(s: &str) -> String {
        print(&C::from(s), Style::Compact, &Spelling::default(), &mut 0)
    }

    #[test]
    fn adjacent_literals_keep_each_byte_even_before_digits() {
        let bytes: String = (0..128u8).flat_map(|b| [char::from(b), '7', 'a']).collect();
        let value = bytes.repeat(8);
        let code = print(
            &literal(&value),
            Style::Compact,
            &Spelling::default(),
            &mut 0,
        );
        assert!(code.lines().count() > 1);
        assert!(code.lines().all(|line| line.len() <= COMPACT_WIDTH));
        assert_eq!(literal("").0, [Tok::Lit("\"\"".into())]);
        let source = format!(
            "constexpr char s[] = {code};
             static_assert(sizeof s == {} + 1);
             constexpr bool check() {{
                 for (int i = 0; i < sizeof s - 1; i += 3)
                     if (s[i] != i/3%128 || s[i+1] != '7' || s[i+2] != 'a') return false;
                 return true;
             }}
             static_assert(check()); int main() {{}}",
            value.len()
        );
        crate::cxx::build(source.as_bytes(), &["-std=c++17", "-x", "c++"]).unwrap();
    }

    #[test]
    fn compact_wraps_across_parts_without_splitting_tokens() {
        let statement = "puts(\"literal with spaces\");";
        let part = C::from(statement.repeat(50).as_str());
        let mut column = 0;
        let mut text = String::new();
        for _ in 0..3 {
            text += &print(&part, Style::Compact, &Spelling::default(), &mut column);
        }
        assert!(text.lines().all(|line| line.len() <= COMPACT_WIDTH));
        assert_eq!(text.replace('\n', ""), statement.repeat(150));
        assert_eq!(
            lex(&text)
                .iter()
                .filter(|t| matches!(t, Tok::Lit(_)))
                .count(),
            150
        );
    }

    #[test]
    fn locals_can_reuse_only_letters_outside_generated_scopes_and_directives() {
        let mut runtime = C::from("#define flag z\nint helper(int x, int y, int z);");
        let mut function = c!(
            "int {}(int {}) {{ int x = 1; return {} + x; }}",
            Name::Fn(0),
            Name::Local(0),
            Name::Local(0)
        );
        let spelling = prepare(&mut [&mut runtime, &mut function], Style::Compact);
        assert_eq!(spelling.names[&Name::Local(0)], "y");
        assert_ne!(spelling.names[&Name::Fn(0)], "y");
        assert!(!spelling.macros.contains_key("y"));
    }

    #[test]
    fn no_generated_name_is_a_header_global() {
        for global in ["tm", "nan", "NAN", "dup", "brk", "ffs", "EIO"] {
            assert!(KEYWORDS.contains(&global), "{global}");
        }
    }

    #[test]
    fn compact_keeps_only_the_spaces_cpp_needs() {
        let s = "static int64_t f(int64_t a) {\n    return a + +1 - -2 < 3 > 4; // x\n}\n";
        assert_eq!(
            compact(s),
            "static int64_t f(int64_t a){return a+ +1- -2<3>4;}"
        );
    }

    #[test]
    fn literals_and_preprocessor_lines_are_kept_whole() {
        let s = "#include <cstdio>\nputs(\"a  // b \\\" c\"); char c = '\\'';\n#define X 1\nX;";
        assert_eq!(
            compact(s),
            "#include <cstdio>\nputs(\"a  // b \\\" c\");char c='\\'';\n#define X 1\nX;"
        );
    }

    #[test]
    fn numbers_stay_numbers() {
        assert_eq!(
            compact("x = 1.5e+3 + y; z = 0x1e - 1;"),
            "x=1.5e+3+y;z=0x1e -1;"
        );
        assert_eq!(compact("a - - b; a & & b;"), "a- -b;a& &b;");
        assert_eq!(
            compact("extern \"C\" const char* u = L \"x\";"),
            "extern\"C\" const char*u=L \"x\";"
        );
    }

    #[test]
    fn a_template_is_filled_with_tokens_not_text() {
        let body = c!("return {} + 1;", Name::Local(3));
        let f = c!("int {}() {{ S x{{}}; {} }}", Name::Fn(0), &body);
        assert_eq!(
            print(&f, Style::Compact, &Spelling::default(), &mut 0),
            "int f0(){S x{};return l3+1;}"
        );
    }

    #[test]
    fn only_private_names_outside_directives_are_renamed_directly() {
        let mut c = C::from(
            "#define CPL_L static inline\n#define a cpl_keep\nCPL_L int cpl_f() { return cpl_keep + CPL_LIMIT; }\n",
        );
        let s = prepare(&mut [&mut c], Style::Compact);
        assert!(s.defines().0.is_empty());
        assert_ne!(s.words["cpl_f"], "a");
        assert_ne!(s.words["CPL_LIMIT"], s.words["cpl_f"]);
        let text = print(&c, Style::Compact, &s, &mut 0);
        assert!(
            text.ends_with(&format!(
                "CPL_L int {}(){{return cpl_keep+{};}}",
                s.words["cpl_f"], s.words["CPL_LIMIT"]
            )),
            "{text}"
        );
        assert!(prepare(&mut [&mut c], Style::Readable).words.is_empty());
    }

    #[test]
    fn a_word_said_often_enough_gets_a_macro_and_one_said_once_does_not() {
        let mut c =
            C::from("int64_t f(int64_t a, int64_t b, int64_t c, int64_t d) { return memcpy; }");
        let s = prepare(&mut [&mut c], Style::Compact);
        assert_eq!(
            s.words.get("int64_t").map(String::len),
            Some(1),
            "{:?}",
            s.words
        );
        assert!(!s.words.contains_key("memcpy") && !s.words.contains_key("return"));
        let text = print(&s.defines(), Style::Compact, &s, &mut 0)
            + &print(&c, Style::Compact, &s, &mut 0);
        assert_eq!(text.matches("int64_t").count(), 1, "{text}");
        assert!(
            text.starts_with("#define ") && !text.contains("int64_t a"),
            "{text}"
        );
    }

    #[test]
    fn readable_and_compact_lex_back_to_the_same_tokens() {
        let s = "struct S { int a; }; int f() { if (a) { return S{1}; } return 2; }";
        let mut toks = lex(s);
        for at in [21, 12, 5] {
            toks.insert(at, Tok::Nl);
        }
        for style in [Style::Readable, Style::Compact] {
            let strip =
                |ts: Vec<Tok>| -> Vec<Tok> { ts.into_iter().filter(|t| *t != Tok::Nl).collect() };
            assert_eq!(
                strip(lex(&print(
                    &C(toks.clone()),
                    style,
                    &Spelling::default(),
                    &mut 0
                ))),
                strip(toks.clone()),
                "{style:?}"
            );
        }
    }
}
