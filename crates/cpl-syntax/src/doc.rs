//! Doc comments: which lines are documentation, and what a doc says.
//!
//! The one reader of `///` text. `cpl doc`, the docs site, hover, the
//! outline and the doc-example suite all read a doc through [`DocText`],
//! so a `cost:` line or an `example:` means the same to each of them
//! (std/README.md is the standard they follow).

/// The text after `///` when `line` is a doc comment line; a `////` ruler
/// is not one.
pub fn doc_line(line: &str) -> Option<&str> {
    let body = line.trim().strip_prefix("///")?;
    if body.starts_with('/') {
        return None;
    }
    Some(body.strip_prefix(' ').unwrap_or(body))
}

/// The `///` lines directly above the line holding byte `at` of `text`,
/// past any decorators between them, joined and trimmed.
pub fn doc_above(text: &str, at: usize) -> String {
    let head = text.get(..at.min(text.len())).unwrap_or("");
    let line_start = head.rfind('\n').map_or(0, |i| i + 1);
    let mut lines = Vec::new();
    for line in head[..line_start].lines().rev() {
        match doc_line(line) {
            Some(doc) => lines.push(doc),
            None if decorators_only(line) => {}
            None => break,
        }
    }
    lines.reverse();
    lines.join("\n").trim().to_string()
}

/// Whether `line` is only decorators (`@memo`, `@check(n: 5)`), not
/// `@get pub fn cw(self) -> Dir4 = ..`, a declaration whose doc is its own.
pub fn decorators_only(line: &str) -> bool {
    let mut rest = line.trim();
    while let Some(after) = rest.strip_prefix('@') {
        let name = after.trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
        rest = match name.strip_prefix('(') {
            Some(args) => {
                let mut depth = 1;
                let Some(close) = args.find(|c| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    depth == 0
                }) else {
                    return true;
                };
                &args[close + 1..]
            }
            None => name,
        }
        .trim_start();
    }
    line.trim_start().starts_with('@') && rest.is_empty()
}

/// The labelled lines of a doc, std/README.md's facts about an operation.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Facts {
    pub cost: Option<String>,
    pub traps: Option<String>,
    pub empty: Option<String>,
    pub ties: Option<String>,
    pub order: Option<String>,
}

/// What a `cost:` fact's `O(..)` holds: `n log n` for `O(n log n)
/// amortized`; `None` for a cost written another way.
pub fn big_o(cost: &str) -> Option<&str> {
    let body = cost.trim().strip_prefix("O(")?;
    let mut depth = 1;
    let close = body.find(|c| {
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        depth == 0
    })?;
    // `O(n) amortized`, `O(n log n) comparisons, O(n) space`: the words after
    // qualify the leading bound; `O(n) + O(m)` is not one bound.
    let rest = body[close + 1..].trim_start();
    (rest.is_empty() || rest.starts_with(|c: char| c == ',' || c.is_alphabetic()))
        .then(|| &body[..close])
}

impl Facts {
    /// The labels, in the order std/README.md lists them.
    pub const LABELS: [&'static str; 5] = crate::grammar::DOC_FACTS;

    fn slot(&mut self, label: &str) -> Option<&mut Option<String>> {
        let i = Self::LABELS.iter().position(|l| *l == label)?;
        [
            &mut self.cost,
            &mut self.traps,
            &mut self.empty,
            &mut self.ties,
            &mut self.order,
        ]
        .into_iter()
        .nth(i)
    }
}

/// An example in a doc: a fenced ```` ``` ```` / ```` ```cp ```` block, or an
/// `example:` line, `` `setup; expr == value` `` with optional
/// `` (stdin `...`) ``, `(empty stdin)`, `(traps R0401)` or `(error E0302)` tags.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Example {
    /// The program text: a block's lines, or a line's backticked code.
    /// `None` for an `example:` line that is prose rather than code.
    pub code: Option<String>,
    /// The `example:` line as written, after the label; for a block, its code.
    pub text: String,
    /// The 0-based line of the doc the code starts on.
    pub line: u32,
    pub block: bool,
    /// Standard input as written, without a final newline.
    pub stdin: Option<String>,
    /// The diagnostic or trap code the example stops with.
    pub expect: Option<String>,
}

impl Example {
    /// Its top-level [`statements`].
    pub fn statements(&self) -> Vec<String> {
        self.code
            .as_deref()
            .map_or_else(Vec::new, |code| statements(code, self.block))
    }

    /// An `example:` line's text, after the label.
    pub fn from_line(text: &str) -> Example {
        one_line(text.trim(), 0)
    }

    /// The statements before the last, the last one's expression, and the
    /// value after its top-level ` == `, if any: `(["let x = 1"], "x + 1", Some("2"))`.
    pub fn claim(&self) -> (Vec<String>, String, Option<String>) {
        let mut setup = self.statements();
        let last = setup.pop().unwrap_or_default();
        let sides = split_top(&last, " == ");
        match sides.split_last() {
            Some((value, expr)) if !expr.is_empty() => {
                (setup, expr.join(" == "), Some(value.to_string()))
            }
            _ => (setup, last, None),
        }
    }
}

/// The top-level statements of example code: `;`-separated on a line; in
/// a block, a line that is indented or opens with a closing bracket
/// continues the statement above.
pub fn statements(code: &str, block: bool) -> Vec<String> {
    if !block {
        return split_top(code, ";")
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
    }
    let mut parts: Vec<String> = Vec::new();
    for line in code.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with("//") {
            continue;
        }
        match parts.last_mut() {
            Some(last) if line.starts_with([' ', '\t', ')', ']', '}']) => {
                last.push('\n');
                last.push_str(line);
            }
            _ => parts.push(line.to_string()),
        }
    }
    parts
}

/// A doc comment read as std/README.md writes one.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct DocText {
    /// The doc without its fact and `example:` lines. Fenced blocks stay.
    pub prose: String,
    pub facts: Facts,
    pub examples: Vec<Example>,
    /// `short: the first position >= x`: what tells the item from its neighbours, for a
    /// completion or search row.
    pub short: Option<String>,
    /// `param g: any graph whose arcs carry a weight`: what to pass, per parameter, in the
    /// order written.
    pub params: Vec<(String, String)>,
    /// `` see: `bfs` (unweighted), `bellman_ford` (negative weights) ``: the neighbours, each
    /// with the case it is for.
    pub see: Vec<See>,
}

/// One entry of a `see:` line: the item's name as written, and when to reach for it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct See {
    pub name: String,
    pub why: Option<String>,
}

/// A `see:` line's entries: `` `name` (why) `` separated by commas outside brackets.
fn see(text: &str) -> Vec<See> {
    // Split at commas outside brackets; a reason may hold an apostrophe, so no quotes here.
    let mut depth = 0usize;
    text.split(|c| {
        if matches!(c, '(' | '[') {
            depth += 1;
        } else if matches!(c, ')' | ']') {
            depth = depth.saturating_sub(1);
        }
        c == ',' && depth == 0
    })
    .filter_map(|part| {
        let part = part.trim();
        let (name, rest) = match part.strip_prefix('`') {
            Some(body) => body.split_once('`')?,
            None => part.split_once(' ').unwrap_or((part, "")),
        };
        let why = rest.trim();
        let why = why
            .strip_prefix('(')
            .and_then(|w| w.strip_suffix(')'))
            .unwrap_or(why);
        (!name.is_empty()).then(|| See {
            name: name.to_string(),
            why: (!why.is_empty()).then(|| why.to_string()),
        })
    })
    .collect()
}

impl DocText {
    pub fn parse(doc: &str) -> DocText {
        Self::parse_with_blocks(doc, true)
    }

    /// For clients that render the examples separately from the prose.
    pub fn separate_examples(doc: &str) -> DocText {
        Self::parse_with_blocks(doc, false)
    }

    fn parse_with_blocks(doc: &str, keep_blocks: bool) -> DocText {
        let mut out = DocText::default();
        let mut prose = Vec::new();
        let mut fence_start = 0;
        // (code start, indent, lines) of an open CP fence
        let mut fence: Option<(u32, usize, Vec<&str>)> = None;
        let mut see_text = String::new();
        // The entry a continuation line extends.
        let mut last = Line::Prose;
        read(doc, &mut out.facts, &mut |at, line, kind| {
            match kind {
                Line::Example => return out.examples.push(one_line(line, at)),
                Line::Short => out.short = Some(line.to_string()),
                Line::See => {
                    if !see_text.is_empty() {
                        see_text.push_str(", ");
                    }
                    see_text.push_str(line);
                }
                Line::Param => {
                    let (name, text) = line.split_once(": ").unwrap_or((line, ""));
                    out.params
                        .push((name.trim().to_string(), text.trim().to_string()));
                }
                Line::More => {
                    let text = match last {
                        Line::Short => out.short.as_mut(),
                        Line::See => Some(&mut see_text),
                        Line::Param | Line::Prose | Line::Example | Line::More => {
                            out.params.last_mut().map(|(_, text)| text)
                        }
                        Line::Open | Line::Code | Line::Close => None,
                    };
                    if let Some(text) = text {
                        text.push(' ');
                        text.push_str(line);
                    }
                    return;
                }
                Line::Prose | Line::Open | Line::Code | Line::Close => {}
            }
            if matches!(kind, Line::Short | Line::See | Line::Param) {
                last = kind;
                return;
            }
            if matches!(kind, Line::Open) {
                fence_start = prose.len();
            }
            prose.push(line);
            match (kind, &mut fence) {
                (Line::Open, _) => {
                    fence = Some((at + 1, line.len() - line.trim_start().len(), Vec::new()))
                }
                (Line::Code, Some((_, _, code))) => code.push(line),
                (Line::Close, Some((start, indent, code))) => {
                    if !keep_blocks {
                        prose.truncate(fence_start);
                    }
                    let code: Vec<&str> = code
                        .iter()
                        .map(|l| l.get(*indent..).unwrap_or(l.trim_start()))
                        .collect();
                    let code = code.join("\n") + "\n";
                    out.examples.push(Example {
                        code: Some(code.clone()),
                        text: code,
                        line: *start,
                        block: true,
                        stdin: None,
                        expect: None,
                    });
                    fence = None;
                }
                _ => {}
            }
        });
        out.prose = prose.join("\n").trim().to_string();
        out.see = see(&see_text);
        out
    }
}

impl Facts {
    /// Only the facts of `doc`, as [`DocText::parse`] reads them.
    pub fn parse(doc: &str) -> Facts {
        let mut facts = Facts::default();
        read(doc, &mut facts, &mut |_, _, _| {});
        facts
    }
}

/// What a doc line that is not a fact is to [`DocText::parse`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    Prose,
    /// The text after `example:`.
    Example,
    /// The text after `short:`, `see:` and `param ` (`name: what to pass`), and a line that
    /// continues one of them.
    Short,
    See,
    Param,
    More,
    /// The fence opening a CP code block, its code lines, its closing fence;
    /// all three are prose too.
    Open,
    Code,
    Close,
}

/// Reads `doc` once: its facts into `facts`, every other line to `each`.
fn read<'a>(doc: &'a str, facts: &mut Facts, each: &mut dyn FnMut(u32, &'a str, Line)) {
    // A label line is a fact only where a paragraph could start: first,
    // after a blank line, or after another fact or `example:`. A line
    // under a fact continues it.
    let (mut block_open, mut fact): (bool, Option<&str>) = (true, None);
    // Whether a fence is open, and whether it holds CP code.
    let mut fence: Option<bool> = None;
    // Whether the line above is a `short:`, `see:` or `param` entry a line can continue.
    let mut entry = false;
    for (at, line) in doc.lines().enumerate() {
        let at = at as u32;
        let marker = line.trim();
        let kind = if let Some(cp) = fence {
            match (marker == "```", cp) {
                (true, cp) => {
                    (fence, block_open) = (None, true);
                    if cp {
                        Line::Close
                    } else {
                        Line::Prose
                    }
                }
                (false, true) => Line::Code,
                (false, false) => Line::Prose,
            }
        } else if let Some(language) = marker.strip_prefix("```") {
            (fact, block_open, entry) = (None, false, false);
            let cp = matches!(language.trim(), "" | "cp");
            fence = Some(cp);
            if cp {
                Line::Open
            } else {
                Line::Prose
            }
        } else if let Some(rest) = marker.strip_prefix("example:") {
            (fact, block_open) = (None, true);
            entry = false;
            each(at, rest.trim(), Line::Example);
            continue;
        } else if let Some((kind, rest)) = entry_line(marker).filter(|_| block_open) {
            (fact, entry) = (None, true);
            each(at, rest, kind);
            continue;
        } else if entry && !marker.is_empty() && fact_line(line).is_none() {
            each(at, marker, Line::More);
            continue;
        } else {
            entry = false;
            if block_open {
                if let Some((label, text)) = fact_line(line) {
                    if let Some(slot) = facts.slot(label).filter(|slot| slot.is_none()) {
                        *slot = Some(text.to_string());
                        fact = Some(label);
                        continue;
                    }
                }
            }
            match fact
                .and_then(|label| facts.slot(label))
                .and_then(Option::as_mut)
            {
                Some(text) if !marker.is_empty() && fact_line(line).is_none() => {
                    text.push(' ');
                    text.push_str(marker);
                    continue;
                }
                _ => {
                    fact = None;
                    block_open = marker.is_empty();
                    Line::Prose
                }
            }
        };
        each(at, line, kind);
    }
}

/// `short: text`, `see: text` or `param name: text` as its kind and text.
fn entry_line(marker: &str) -> Option<(Line, &str)> {
    let entry = |label: &str, kind| {
        let rest = marker.strip_prefix(label)?.trim();
        (!rest.is_empty()).then_some((kind, rest))
    };
    entry("short: ", Line::Short)
        .or_else(|| entry("see: ", Line::See))
        .or_else(|| entry("param ", Line::Param).filter(|(_, rest)| rest.contains(": ")))
}

/// `cost: O(n)` as `("cost", "O(n)")`: a word at the start of the line,
/// a colon and a space.
fn fact_line(line: &str) -> Option<(&str, &str)> {
    let (label, text) = line.split_once(": ")?;
    let text = text.trim();
    (label.bytes().all(|b| b.is_ascii_lowercase()) && !label.is_empty() && !text.is_empty())
        .then_some((label, text))
}

fn one_line(text: &str, line: u32) -> Example {
    let mut example = Example {
        code: None,
        text: text.to_string(),
        line,
        block: false,
        stdin: None,
        expect: None,
    };
    let Some((code, mut tail)) = text
        .strip_prefix('`')
        .and_then(|after| after.split_once('`'))
    else {
        return example;
    };
    let (mut stdin, mut expect) = (None, None);
    loop {
        tail = tail.trim();
        if tail.is_empty() {
            break;
        }
        if let Some(rest) = tail.strip_prefix("(stdin `") {
            let Some((given, rest)) = rest.split_once("`)") else {
                return example;
            };
            stdin = Some(given.to_string());
            tail = rest;
        } else if let Some(rest) = tail.strip_prefix("(empty stdin)") {
            stdin = Some(String::new());
            tail = rest;
        } else if let Some(rest) = tail
            .strip_prefix("(traps ")
            .or_else(|| tail.strip_prefix("(error "))
        {
            let Some((code, rest)) = rest.split_once(')') else {
                return example;
            };
            expect = Some(code.trim().to_string());
            tail = rest;
        } else {
            return example;
        }
    }
    example.code = Some(code.to_string());
    example.stdin = stdin;
    example.expect = expect;
    example
}

/// `code` split at each `sep` outside brackets, strings and char literals,
/// each part trimmed.
pub fn split_top<'a>(code: &'a str, sep: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    let (mut depth, mut quote, mut escape, mut start) = (0usize, None, false, 0);
    let mut chars = code.char_indices();
    while let Some((at, c)) = chars.next() {
        if let Some(q) = quote {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 && code[at..].starts_with(sep) => {
                parts.push(code[start..at].trim());
                start = at + sep.len();
                for _ in 1..sep.chars().count() {
                    chars.next();
                }
            }
            _ => {}
        }
    }
    parts.push(code[start..].trim());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_doc_stops_at_the_declaration_above_even_a_decorated_one() {
        let text = "/// Clockwise.\n@get pub fn cw(self) -> D = d\n/// Back.\n@memo\n@check(n: (5))\nfn back(self) -> D = d\n";
        assert_eq!(doc_above(text, text.find("fn back").unwrap()), "Back.");
        assert_eq!(
            doc_above(text, text.find("pub fn cw").unwrap()),
            "Clockwise."
        );
    }

    #[test]
    fn facts_examples_and_prose_come_apart() {
        let doc = "Sums it.\n\ncost: O(n)\ntraps: never\ntrap: `x`\n\nexample: `let x = 1; x + 1 == 2`\nexample: `read() == [3]` (stdin `3`)\nexample: words, not code\n```cp\nlet a = 1\n    + 2\nassert(a == 3)\n```\nties: none here: really\n  and more\n\nA sentence ending in\norder: is prose";
        let d = DocText::parse(doc);
        assert_eq!(d.facts.cost.as_deref(), Some("O(n)"));
        assert_eq!(d.facts.traps.as_deref(), Some("never"));
        assert_eq!(d.facts.ties.as_deref(), Some("none here: really and more"));
        assert_eq!(d.facts.order, None);
        assert_eq!(Facts::parse(doc), d.facts);
        assert!(d.prose.contains("\ntrap: `x`\n"));
        assert_eq!(d.prose, "Sums it.\n\ntrap: `x`\n\n```cp\nlet a = 1\n    + 2\nassert(a == 3)\n```\n\nA sentence ending in\norder: is prose");
        assert_eq!(d.examples.len(), 4);
        assert_eq!(
            d.examples[0].claim(),
            (
                vec!["let x = 1".to_string()],
                "x + 1".to_string(),
                Some("2".to_string())
            )
        );
        assert_eq!(d.examples[1].stdin.as_deref(), Some("3"));
        assert_eq!(d.examples[1].line, 7);
        assert_eq!(d.examples[2].code, None);
        let block = &d.examples[3];
        assert!(block.block);
        assert_eq!(block.line, 10);
        assert_eq!(block.statements(), ["let a = 1\n    + 2", "assert(a == 3)"]);
    }

    #[test]
    fn short_params_and_see_are_read_apart_from_the_prose() {
        let doc = "Shortest distances.\n\nshort: weights >= 0\nparam g: any graph whose arcs\n  carry a weight\nparam from: sources: `[(s, 0)]`\ncost: O(m log m)\nsee: `bfs` (unweighted), `floyd_warshall` (all pairs,\n  small n), `topo`\nexample: `1 == 1`\n\nA param is passed by name.";
        let d = DocText::parse(doc);
        assert_eq!(
            d.prose,
            "Shortest distances.\n\n\nA param is passed by name."
        );
        assert_eq!(d.short.as_deref(), Some("weights >= 0"));
        assert_eq!(
            d.params,
            [
                (
                    "g".to_string(),
                    "any graph whose arcs carry a weight".to_string()
                ),
                ("from".to_string(), "sources: `[(s, 0)]`".to_string())
            ]
        );
        assert_eq!(d.facts.cost.as_deref(), Some("O(m log m)"));
        let see: Vec<_> = d
            .see
            .iter()
            .map(|s| (s.name.as_str(), s.why.as_deref()))
            .collect();
        assert_eq!(
            see,
            [
                ("bfs", Some("unweighted")),
                ("floyd_warshall", Some("all pairs, small n")),
                ("topo", None)
            ]
        );
        assert_eq!(d.examples.len(), 1);
    }

    #[test]
    fn tags_and_top_level_splits() {
        let d = DocText::parse("example: `f(\";\", [a; b]) == 'x'` (empty stdin) (traps R0401)");
        let e = &d.examples[0];
        assert_eq!(e.stdin.as_deref(), Some(""));
        assert_eq!(e.expect.as_deref(), Some("R0401"));
        assert_eq!(e.claim().1, "f(\";\", [a; b])");
        assert_eq!(split_top("a == b == c", " == "), ["a", "b", "c"]);
    }

    #[test]
    fn doc_lines_above_a_declaration() {
        let d = DocText::parse("```text\nnot code (\n```\n```cp\nprint(1)\n```");
        assert_eq!(d.examples.len(), 1);
        assert_eq!(d.examples[0].code.as_deref(), Some("print(1)\n"));
        let src = "//// ruler\n/// One.\n/// Two.\n@cost(O(1))\nfn f() = 1\n";
        assert_eq!(doc_above(src, src.find("fn").unwrap()), "One.\nTwo.");
        assert_eq!(doc_line("  /// x"), Some("x"));
        assert_eq!(doc_line("//// x"), None);
    }

    #[test]
    fn big_o_reads_what_a_cost_holds() {
        assert_eq!(big_o("O(n log n) amortized"), Some("n log n"));
        assert_eq!(big_o("O(1)"), Some("1"));
        assert_eq!(big_o("linear"), None);
        assert_eq!(big_o("O(n log n) comparisons, O(n) space"), Some("n log n"));
        assert_eq!(big_o("O(n) for a value of size n"), Some("n"));
        assert_eq!(big_o("O(n) + O(m)"), None);
    }
}
