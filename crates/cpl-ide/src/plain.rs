//! Doc text for places without Markdown links or math: LSP hover and the
//! terminal. Math written `\( O(n \log n) \)` becomes `O(n log n)`, and an
//! intra-doc link [`up`] or [`text`](Rooted.up) becomes the code `up`.

/// A doc as hover and completion show it, in a reference entry's order: the prose, the
/// first one-line example as code (`expr  // value`), then the facts, math as plain text.
pub fn hover(doc: &str) -> String {
    let d = cpl_syntax::doc::DocText::parse(doc);
    let mut parts = Vec::new();
    if !d.prose.is_empty() {
        parts.push(text(&d.prose));
    }
    if let Some(e) = (d.examples.iter()).find(|e| e.code.is_some() && !e.block) {
        let (mut lines, expr, value) = e.claim();
        lines.push(match value {
            Some(v) => format!("{expr}  // {v}"),
            None => expr,
        });
        parts.push(format!("```cpl\n{}\n```", lines.join("\n")));
    }
    let f = &d.facts;
    let facts = [
        ("cost", &f.cost),
        ("empty", &f.empty),
        ("traps", &f.traps),
        ("ties", &f.ties),
        ("order", &f.order),
    ];
    let facts: Vec<String> = (facts.iter())
        .filter_map(|(label, v)| Some(format!("{label}: {}", text(v.as_deref()?))))
        .collect();
    if !facts.is_empty() {
        parts.extend(facts);
    }
    if !d.params.is_empty() {
        let rows: Vec<String> = (d.params.iter())
            .map(|(name, what)| format!("- `{name}`: {}", text(what)))
            .collect();
        // Parameters answer "how do I call it", so they sit right under the summary.
        parts.insert(usize::from(!d.prose.is_empty()), rows.join("\n"));
    }
    if !d.see.is_empty() {
        let rows: Vec<String> = (d.see.iter())
            .map(|s| match &s.why {
                Some(why) => format!("`{}` ({})", s.name, text(why)),
                None => format!("`{}`", s.name),
            })
            .collect();
        parts.push(format!("related: {}", rows.join(" · ")));
    }
    parts.join("\n\n")
}

/// `doc` with its math in plain Unicode and its intra-doc links as code.
pub fn text(doc: &str) -> String {
    let mut out = String::with_capacity(doc.len());
    let mut rest = doc;
    while let Some(at) = rest.find("\\(") {
        out.push_str(&links(&rest[..at]));
        match rest[at + 2..].find("\\)") {
            Some(end) => {
                out.push_str(&math(&rest[at + 2..at + 2 + end]));
                rest = &rest[at + 2 + end + 2..];
            }
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(&links(rest));
    out
}

/// `text` with each intra-doc link as the code it shows.
pub(crate) fn links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("[`") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        match tail[1..].find("`]") {
            Some(end) => {
                out.push_str(&tail[..end + 2]);
                rest = &tail[end + 3..];
                if let Some((path, after)) = rest.strip_prefix('(').and_then(|r| r.split_once(')'))
                {
                    if path
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
                    {
                        rest = after;
                    }
                }
            }
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// LaTeX math as plain text: commands to their symbols, `^2` to `²`.
pub fn math(tex: &str) -> String {
    const WORDS: [(&str, &str); 19] = [
        ("\\lvert ", "|"),
        (" \\rvert", "|"),
        ("\\lvert", "|"),
        ("\\rvert", "|"),
        ("\\deg", "deg"),
        ("\\log", "log"),
        ("\\ln", "ln"),
        ("\\min", "min"),
        ("\\max", "max"),
        ("\\cdot", "·"),
        ("\\times", "×"),
        ("\\alpha", "α"),
        ("\\Theta", "Θ"),
        ("\\Omega", "Ω"),
        ("\\le", "≤"),
        ("\\ge", "≥"),
        ("\\infty", "∞"),
        ("\\,", " "),
        ("\\;", " "),
    ];
    let mut s = tex.trim().replace("\\_", "_");
    for font in ["\\mathit{", "\\mathrm{", "\\text{"] {
        while let Some(at) = s.find(font) {
            let open = at + font.len();
            let end = s[open..].find('}').map_or(s.len(), |e| open + e);
            let inner = s[open..end].to_string();
            s.replace_range(at..(end + 1).min(s.len()), &inner);
        }
    }
    s = s.replace("\\sqrt ", "√");
    while let Some(at) = s.find("\\sqrt{") {
        let end = s[at..].find('}').map_or(s.len(), |e| at + e);
        let inner = s[at + 6..end].to_string();
        s.replace_range(at..(end + 1).min(s.len()), &format!("√{inner}"));
    }
    for (from, to) in WORDS {
        s = s.replace(from, to);
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '^' {
            out.push(c);
            continue;
        }
        let exponent: String = if chars.peek() == Some(&'{') {
            chars.next();
            chars.by_ref().take_while(|&c| c != '}').collect()
        } else {
            chars.next().map(String::from).unwrap_or_default()
        };
        match exponent
            .chars()
            .map(superscript)
            .collect::<Option<String>>()
        {
            Some(sup) => out.push_str(&sup),
            None => out.push_str(&format!("^({exponent})")),
        }
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("( ", "(")
        .replace(" )", ")")
}

fn superscript(c: char) -> Option<char> {
    Some(match c {
        '0' => '⁰',
        '1' => '¹',
        '2' => '²',
        '3' => '³',
        '4' => '⁴',
        '5' => '⁵',
        '6' => '⁶',
        '7' => '⁷',
        '8' => '⁸',
        '9' => '⁹',
        'n' => 'ⁿ',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{math, text};

    #[test]
    fn hover_puts_the_example_before_the_facts() {
        let doc = "Sorts.\n\ncost: \\(O(n \\log n)\\)\ntraps: never\nexample: `var a = [2, 1]; a.sort(); a == [1, 2]`";
        assert_eq!(
            super::hover(doc),
            "Sorts.\n\n```cpl\nvar a = [2, 1]\na.sort()\na  // [1, 2]\n```\n\ncost: O(n log n)\n\ntraps: never"
        );
    }

    #[test]
    fn hover_lists_what_to_pass_and_what_is_related() {
        let doc = "Shortest paths.\n\nshort: weights at least 0\nparam g: any weighted graph\nparam from: the sources: `[(s, 0)]`\nsee: `bfs` (unweighted), `dial`\ncost: \\(O(m \\log m)\\)";
        assert_eq!(
            super::hover(doc),
            "Shortest paths.\n\n- `g`: any weighted graph\n- `from`: the sources: `[(s, 0)]`\n\ncost: O(m log m)\n\nrelated: `bfs` (unweighted) · `dial`"
        );
    }

    #[test]
    fn doc_text_turns_math_to_unicode_and_links_to_code() {
        assert_eq!(
            text("costs \\( O(n \\log n) \\) per [`up`] and [`walk`](Rooted.up)."),
            "costs O(n log n) per `up` and `walk`."
        );
        assert_eq!(text("a \\( x"), "a \\( x");
        assert_eq!(text("[`a`](a-b) and [`b"), "`a`(a-b) and [`b");
        assert_eq!(text("\\(n^2\\) then [`c`]"), "n² then `c`");
        assert_eq!(math("n^2 + 2^{10} + x^{ab}"), "n² + 2¹⁰ + x^(ab)");
        assert_eq!(math("^{0123456789n}"), "⁰¹²³⁴⁵⁶⁷⁸⁹ⁿ");
        assert_eq!(
            math("\\sqrt{n} \\cdot \\mathit{cnt} \\le 10^9"),
            "√n · cnt ≤ 10⁹"
        );
        assert_eq!(math("\\sqrt n"), "√n");
        assert_eq!(math("O( n )"), "O(n)");
        assert_eq!(math("\\lvert S \\rvert"), "|S|");
    }
}
