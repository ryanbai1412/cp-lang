//! `std_docs(module)`: a std module's documentation as plain data, read from its syntax and the
//! std index (plan/next/design/cli.md 10.1, `cpl doc`). Doc comments are read with the same
//! `doc_above` hover uses, so the reference and hover say the same thing.
use crate::front::{LibManifest, StdParsed};
use cpl_base::log::Topic;
use cpl_db::db::{Computing, DbError, Query};
use cpl_diag::{LineIndex, Span};
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::doc::{doc_above, doc_line, DocText, See};
pub use cpl_syntax::doc::{Example, Facts};
use cpl_syntax::grammar::Decorator;
use std::sync::Arc;

/// A module's documentation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocModule {
    pub name: String,
    /// `std/<name>.cp`.
    pub path: String,
    /// Its `//!` block.
    pub doc: String,
    /// The block less its `start:` and `example:` lines.
    pub prose: String,
    /// The names the block's `start:` line says to read first.
    pub start: Vec<String>,
    pub examples: Vec<Example>,
    pub items: Vec<DocItem>,
    pub links: Vec<DocLink>,
}

/// A declared parameter, independent of whether it has a `param` doc line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocArgument {
    pub name: String,
    pub label: Option<String>,
    pub mode: &'static str,
    pub variadic: bool,
    pub ty: Option<String>,
    pub default: Option<String>,
}

/// A declaration's documentation: an item, or a member of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocItem {
    /// `fn`, `struct`, `enum`, `trait`, `alias`, `const`, `context`, `field` or `variant`.
    pub kind: &'static str,
    pub name: String,
    /// Its first line as written, less decorators and a trailing `:`.
    pub signature: String,
    /// An `@get` function is read without call parentheses.
    pub getter: bool,
    /// A trait method that can also be called by its bare name.
    pub free_form: bool,
    pub arguments: Vec<DocArgument>,
    /// Written function constraints, grouped by subject in declaration order.
    pub bounds: Vec<(String, Vec<String>)>,
    /// Written return (including `lends` or `yields`) or field type.
    pub gives: Option<String>,
    /// Its `///` comment.
    pub doc: String,
    /// The first sentence of its doc, on one line.
    pub summary: String,
    pub prose: String,
    pub facts: Facts,
    /// Its `short:` line: what tells it from its neighbours.
    pub short: Option<String>,
    /// Its `param name: what to pass` lines, in the order written.
    pub params: Vec<(String, String)>,
    /// Its `see:` entries: each neighbour and the case it is for.
    pub see: Vec<See>,
    /// 1-based.
    pub line: u32,
    /// Start of the declared name, in the browser's zero-based LSP UTF-16 coordinates.
    pub definition: Option<(u32, u32)>,
    pub examples: Vec<Example>,
    pub members: Vec<DocItem>,
    /// The other names `@aka` gives it.
    pub aliases: Vec<String>,
    pub links: Vec<DocLink>,
    pub public: bool,
    /// Whether every program has it without a `use` (std's prelude).
    pub prelude: bool,
}

impl DocItem {
    fn add_bound(&mut self, subject: String, bound: ast::Bound) {
        let traits = bound.written_types().map(|text| flat(&text));
        if let Some((_, existing)) = self.bounds.iter_mut().find(|(ty, _)| *ty == subject) {
            existing.extend(traits);
        } else {
            self.bounds.push((subject, traits.collect()));
        }
    }

    fn describe_fn(&mut self, f: &ast::FnDecl) {
        self.getter = f
            .decorators()
            .any(|d| d.name().is_some_and(|n| n.text() == Decorator::Get.name()));
        if let Some(generics) = f.generics() {
            for p in generics.params() {
                if let (Some(name), Some(bound)) = (p.name(), p.bound()) {
                    self.add_bound(name.text().to_owned(), bound);
                }
            }
        }
        if let Some(clause) = f.where_clause() {
            for p in clause.preds() {
                if let (Some(ty), Some(bound)) = (p.ty(), p.bound()) {
                    self.add_bound(flat(&ty.syntax().text()), bound);
                }
            }
        }
        self.gives = f.ret().map(|r| {
            let ret = flat(&r.syntax().text());
            ret.trim_start_matches("->").trim().to_owned()
        });
        let Some(params) = f.params() else { return };
        for p in params.params() {
            let name = p.name().map_or_else(
                || {
                    p.pattern()
                        .map_or_else(String::new, |x| flat(&x.syntax().text()))
                },
                |n| n.text().to_owned(),
            );
            let label = p
                .label()
                .map(|l| l.text().to_owned())
                .or_else(|| p.is_named_only().then(|| name.clone()));
            self.arguments.push(DocArgument {
                name,
                label,
                variadic: p.is_variadic(),
                mode: if p.is_mut() {
                    "mut"
                } else if p.is_var() {
                    "var"
                } else {
                    ""
                },
                ty: p.ty().map(|t| flat(&t.syntax().text())),
                default: p.default().map(|e| flat(&e.syntax().text())),
            });
        }
    }

    /// Whether std's index lists it: a nameable type, trait or fn, not a member, impl or value.
    pub fn indexed(&self) -> bool {
        matches!(self.kind, "builtin" | "struct" | "enum" | "trait" | "fn")
    }
}

/// A ``[`text`](path)`` in a doc that names a std item: the module it is in and its anchor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocLink {
    pub text: String,
    pub path: String,
    pub module: String,
    pub anchor: String,
}

pub struct StdDocs;
impl Query for StdDocs {
    type Key = String;
    type Value = Arc<DocModule>;
    const NAME: &'static str = "std_docs";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, name: &String) -> Result<Arc<DocModule>, DbError> {
        let parsed = db.get::<StdParsed>(name)?;
        let index = db.get::<LibManifest>(&cpl_base::ids::LibId::Std)?;
        // A program also sees the core's public re-exports (R11.6).
        // Keep this out of the program's imports: libraries see the core too.
        let mut reexports = std::collections::BTreeSet::new();
        if let Some(i) = index.core {
            let core = db.get::<StdParsed>(&index.names[i])?;
            for (from, u, _) in cpl_items::modules::uses(core.items()) {
                if u.is_pub() && &from == name {
                    for n in u.names().iter().flat_map(ast::UseNames::names) {
                        reexports.insert(n.text().to_owned());
                    }
                }
            }
        }
        let prelude = |n: &str| reexports.contains(n) || index.prelude.get(n) == Some(name);
        let text = parsed.text();
        let start = |i: &cpl_items::modules::Item| text.span(&i.id.at(Span::new(0, 0))).start;
        let items = parsed.items().iter().map(|i| (start(i), &i.item));
        let short = name.strip_prefix("std.").unwrap_or(name);
        let path = format!("std/{short}.cp");
        let mut docs = module(&text.text, short, &path, items, prelude);
        for item in &mut docs.items {
            inventory(name, item);
        }
        Ok(Arc::new(docs))
    }
}

pub type InventoryRow = cpl_std::inventory::Row<'static>;

/// The rows of `spec/lib/inventory.md`.
pub fn inventory_rows() -> Vec<InventoryRow> {
    cpl_std::inventory::rows(cpl_std::inventory::INVENTORY)
}

/// Adds the names `spec/lib/inventory.md` gives a std item, and each of its members, elsewhere.
/// A member is always qualified: `Monoid.rev` doesn't mean `seq.rev`.
fn inventory(module: &str, item: &mut DocItem) {
    if !matches!(item.kind, "impl" | "trait") {
        aliased(&mut item.aliases, &item.name);
        aliased(&mut item.aliases, &format!("{module}.{}", item.name));
    }
    for m in &mut item.members {
        aliased(&mut m.aliases, &format!("{}.{}", item.name, m.name));
    }
}

fn aliased(aliases: &mut Vec<String>, name: &str) {
    for a in cpl_std::inventory::aliases(name) {
        if aliases.iter().all(|had| had != a) {
            aliases.push(a.to_string());
        }
    }
}

/// The documentation of the module `name` whose text is `text`.
pub(crate) fn module<'a>(
    text: &str,
    name: &str,
    path: &str,
    items: impl Iterator<Item = (u32, &'a ast::Item)>,
    prelude: impl Fn(&str) -> bool,
) -> DocModule {
    let lines = LineIndex::new(text);
    let items = items
        .filter_map(|(base, i)| item(&lines, base, i, &prelude))
        .collect();
    let doc = module_doc(text);
    let parsed = DocText::parse(&doc);
    let (prose, start) = outline(&parsed.prose);
    let examples = parsed.examples;
    DocModule {
        name: name.to_string(),
        path: path.to_string(),
        doc,
        prose,
        start,
        examples,
        items,
        links: Vec::new(),
    }
}

/// The documentation of each `(path, text)`, in order, its links resolved among them.
pub fn files(files: &[(&str, &str)]) -> Vec<DocModule> {
    let mut out: Vec<_> = files.iter().map(|(path, text)| file(text, path)).collect();
    link(&mut out);
    out
}

/// The documentation of a file outside std, read from its text alone.
fn file(text: &str, path: &str) -> DocModule {
    let parsed = cpl_syntax::parse(text);
    let items: Vec<ast::Item> = parsed.items().filter_map(ast::Item::cast).collect();
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = file.strip_suffix(".cp").unwrap_or(file);
    module(text, name, path, items.iter().map(|i| (0, i)), |_| false)
}

/// Core's primitive types' docs, laid out like a std module: a `//!` block, then each type's
/// `///` block above its `type <Name>` line.
const BUILTIN: &str = include_str!("builtin.doc");

/// The module the docs file core's primitive types under.
pub(crate) const BUILTIN_MODULE: &str = "builtin";

/// The names in every program's scope that no module declares: core's primitive types.
pub(crate) fn builtin() -> DocModule {
    let doc = module_doc(BUILTIN);
    let parsed = DocText::parse(&doc);
    let (prose, start) = outline(&parsed.prose);
    let examples = parsed.examples;
    let items = (cpl_ty::prim::Prim::ALL.into_iter())
        .map(|p| {
            let signature = format!("type {}", p.name());
            let at = (BUILTIN.find(&format!("\n{signature}\n"))).map_or(BUILTIN.len(), |i| i + 1);
            let name = p.name().to_string();
            DocItem {
                public: true,
                prelude: true,
                ..entry(BUILTIN, "builtin", name, signature, at)
            }
        })
        .collect();
    DocModule {
        name: BUILTIN_MODULE.to_string(),
        path: "crates/cpl-driver/src/builtin.doc".to_string(),
        doc,
        prose,
        start,
        examples,
        items,
        links: Vec::new(),
    }
}

/// The `//!` lines that open the file.
fn module_doc(text: &str) -> String {
    let lines = (text.lines())
        .take_while(|l| l.trim().is_empty() || l.trim_start().starts_with("//!"))
        .filter_map(|l| l.trim_start().strip_prefix("//!"))
        .map(|l| l.strip_prefix(' ').unwrap_or(l).trim_end());
    lines.collect::<Vec<_>>().join("\n").trim().to_string()
}

/// The prose of the `//!` block opening module text `text`, as the reference shows it.
pub(crate) fn module_prose(text: &str) -> String {
    outline(&DocText::parse(&module_doc(text)).prose).0
}

/// A module doc's prose, and the names of its `start:` line.
fn outline(doc: &str) -> (String, Vec<String>) {
    let mut start = Vec::new();
    let mut kept = Vec::new();
    for line in doc.lines() {
        match line.trim_start().strip_prefix("start:") {
            Some(names) => start.extend(
                (names.split(','))
                    .map(|n| n.trim().trim_matches('`').to_string())
                    .filter(|n| !n.is_empty()),
            ),
            None => kept.push(line),
        }
    }
    (kept.join("\n").trim().to_string(), start)
}

/// `it`'s documentation, its spans counted from byte `base` of `text`.
fn item(
    lines: &LineIndex,
    base: u32,
    it: &ast::Item,
    prelude: &dyn Fn(&str) -> bool,
) -> Option<DocItem> {
    use ast::Decl as D;
    let text = lines.text();
    let at = |s: Span| Span::new(s.start + base, s.end + base);
    let decl = it.decl()?;
    let kind = match &decl {
        D::Fn(_) => "fn",
        D::Struct(_) => "struct",
        D::Enum(_) => "enum",
        D::Trait(_) => "trait",
        D::TypeAlias(_) => "type",
        D::Const(_) => "const",
        D::Context(_) => "struct",
        D::Impl(_) => "impl",
        D::Domain(_) | D::Mod(_) | D::Extern(_) | D::Use(_) => return None,
    };
    let token = it.name();
    let name = if let D::Impl(i) = &decl {
        let ty = slice(text, at(i.self_ty()?.syntax().span()));
        ty.split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()?
            .to_string()
    } else {
        token.as_ref()?.text().to_string()
    };
    let from = at(decl.syntax().span()).start as usize;
    let signature = match &decl {
        D::Fn(f) => flat(slice(text, at(f.signature_span()))),
        D::Struct(_)
        | D::Enum(_)
        | D::Trait(_)
        | D::TypeAlias(_)
        | D::Const(_)
        | D::Context(_)
        | D::Impl(_)
        | D::Domain(_)
        | D::Mod(_)
        | D::Extern(_)
        | D::Use(_) => head(text, from),
    };
    let mut out = entry(text, kind, name, signature, from);
    out.definition = token.map(|t| lines.to_utf16(at(t.span()).start));
    if let D::Fn(f) = &decl {
        out.describe_fn(f);
    }
    out.public = it.is_pub();
    out.prelude = out.public && prelude(&out.name);
    out.aliases = aliases(&it.decorators(), |s| slice(text, at(s)));
    out.members = members(lines, base, &decl);
    // Importing a trait also brings its free-form methods into scope
    // (R01.10.1), even if the prelude doesn't list the methods separately.
    for m in &mut out.members {
        m.prelude = m.free_form && (out.prelude || prelude(&m.name));
    }
    Some(out)
}

/// A declaration's variants, fields and fns, in that order; a trait's or impl's fns are public.
fn members(lines: &LineIndex, base: u32, decl: &ast::Decl) -> Vec<DocItem> {
    use ast::Decl as D;
    let text = lines.text();
    let at = |s: Span| Span::new(s.start + base, s.end + base);
    let one = |kind, name: Option<cpl_syntax::SyntaxToken>, span: Span, node: Span| {
        let token = name?;
        let s = flat(slice(text, at(span)));
        let mut member = entry(
            text,
            kind,
            token.text().to_string(),
            s,
            at(node).start as usize,
        );
        member.definition = Some(lines.to_utf16(at(token.span()).start));
        Some(member)
    };
    let (variants, fields, block, public) = match decl {
        D::Struct(s) => (Vec::new(), s.fields(), s.members(), false),
        D::Enum(e) => (e.variants(), Vec::new(), e.members(), false),
        D::Trait(t) => (Vec::new(), t.fields(), t.members(), true),
        D::Context(c) => (Vec::new(), c.fields(), c.members(), false),
        D::Impl(i) => (Vec::new(), Vec::new(), i.members(), true),
        D::Fn(_)
        | D::TypeAlias(_)
        | D::Const(_)
        | D::Domain(_)
        | D::Mod(_)
        | D::Extern(_)
        | D::Use(_) => return Vec::new(),
    };
    let mut out: Vec<DocItem> = (variants.iter())
        .filter_map(|v| one("variant", v.name(), v.syntax().span(), v.syntax().span()))
        .collect();
    for f in fields {
        let span = f.syntax().span();
        if let Some(mut m) = one("field", f.name(), span, span) {
            m.gives = f.ty().map(|t| flat(&t.syntax().text()));
            m.public = public || f.is_pub();
            out.push(m);
        }
    }
    for f in block.iter().flat_map(|m| m.fns()) {
        if let Some(mut m) = one("fn", f.name(), f.signature_span(), f.syntax().span()) {
            m.describe_fn(&f);
            m.public = public || f.is_pub();
            // Only free-form trait methods can be imported by their bare
            // name. Other members may share a prelude function's spelling.
            m.free_form = matches!(decl, D::Trait(_))
                && f.decorators().any(|d| {
                    d.name()
                        .is_some_and(|n| n.text() == Decorator::FreeForm.name())
                });
            out.push(m);
        }
    }
    out
}

pub(crate) fn declaration_doc(text: &str, at: usize) -> String {
    // Only a declaration that opens its line has the doc above it: a field of a one-line
    // `struct P(x: Int)` does not take the struct's.
    let line_start = text
        .get(..at)
        .unwrap_or("")
        .rfind('\n')
        .map_or(0, |i| i + 1);
    let opens_line = text
        .get(line_start..at)
        .is_some_and(|s| s.trim().is_empty());
    if opens_line {
        doc_above(text, at)
    } else {
        String::new()
    }
}

fn entry(text: &str, kind: &'static str, name: String, signature: String, at: usize) -> DocItem {
    let doc = declaration_doc(text, at);
    let head = text.get(..at).unwrap_or("");
    let decorators = (text.get(at..).unwrap_or("").lines())
        .take_while(|l| l.trim_start().starts_with('@'))
        .count();
    let first = (head.matches('\n').count() + decorators) as u32;
    let lines = doc.lines().count() as u32;
    let parsed = DocText::parse(&doc);
    let examples = (parsed.examples.into_iter())
        .map(|mut e| {
            e.line += (head.matches('\n').count() as u32 + 1).saturating_sub(lines);
            e
        })
        .collect();
    let summary = squeeze(summary(&doc));
    DocItem {
        kind,
        name,
        signature,
        getter: false,
        free_form: false,
        arguments: Vec::new(),
        bounds: Vec::new(),
        gives: None,
        summary,
        prose: parsed.prose,
        facts: parsed.facts,
        short: parsed.short,
        params: parsed.params,
        see: parsed.see,
        line: first + 1,
        definition: None,
        examples,
        members: Vec::new(),
        aliases: Vec::new(),
        links: Vec::new(),
        public: false,
        prelude: false,
        doc,
    }
}

/// The first sentence of `doc`'s first paragraph: a period ends it only before a space or the
/// paragraph's end, so `a[l..r]` and `1.5` do not.
fn summary(doc: &str) -> &str {
    let paragraph = doc.split("\n\n").next().unwrap_or("");
    if paragraph.starts_with("```") {
        return "";
    }
    let bytes = paragraph.as_bytes();
    let end = (0..bytes.len())
        .find(|&i| bytes[i] == b'.' && bytes.get(i + 1).is_none_or(|c| c.is_ascii_whitespace()));
    end.map_or(paragraph, |end| &paragraph[..=end])
}

/// `@aka("a", "b")`'s names.
fn aliases<'t>(decorators: &[ast::Decorator], text: impl Fn(Span) -> &'t str) -> Vec<String> {
    let aka = decorators
        .iter()
        .filter(|d| d.name().is_some_and(|n| n.text() == "aka"));
    aka.filter_map(|d| d.args())
        .flat_map(|args| {
            let inner = text(args.syntax().span());
            let inner = inner.trim().trim_start_matches('(').trim_end_matches(')');
            (inner.split(','))
                .map(|n| n.trim().trim_matches(['"', '`']).to_string())
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The declaration's line at byte `at`, less a trailing `:` and a one-line fn's `= body`; a head
/// whose brackets break across lines is read back onto one, as `struct P(\n    x: Int,\n)` reads
/// `struct P(x: Int)`.
pub(crate) fn head(text: &str, at: usize) -> String {
    let from = text
        .get(..at)
        .unwrap_or("")
        .rfind('\n')
        .map_or(0, |i| i + 1);
    let lines = (text[from..].lines())
        .skip_while(|l| cpl_syntax::doc::decorators_only(l) || doc_line(l).is_some());
    let mut joined = String::new();
    let mut depth = 0i32;
    for line in lines {
        let line = line.split(" //").next().unwrap_or(line);
        joined.push_str(line);
        joined.push('\n');
        depth += line.matches(['(', '[', '{']).count() as i32;
        depth -= line.matches([')', ']', '}']).count() as i32;
        if depth <= 0 {
            break;
        }
    }
    let line = flat(joined.trim_end().trim_end_matches(':'));
    let file = cpl_syntax::parse(&line);
    match file.root.descendants().find_map(ast::FnDecl::cast) {
        Some(f) => line[..f.signature_span().end as usize]
            .trim_end()
            .to_string(),
        None => line,
    }
}

/// The text `s` covers; empty for a span the text does not hold.
fn slice(text: &str, s: Span) -> &str {
    text.get(s.start as usize..s.end as usize).unwrap_or("")
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A signature on one line however it is laid out: no space inside its brackets, and no comma
/// a line break left before a closer.
fn flat(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        let closes = word.starts_with([')', ']', '}']);
        if closes && out.ends_with(',') && text.contains('\n') {
            out.pop();
        }
        if !(out.is_empty() || out.ends_with(['(', '[', '{']) || closes) {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Fills each doc's links: every ``[`text`](path)`` whose path's first segment is an item of one
/// of `modules`, its own module first.
pub(crate) fn link(modules: &mut [DocModule]) {
    let owners: Vec<(String, String)> = (modules.iter())
        .flat_map(|m| m.items.iter().map(|i| (i.name.clone(), m.name.clone())))
        .collect();
    for m in modules.iter_mut() {
        let own = m.name.clone();
        let find = |path: &str| {
            let first = path.split('.').next().unwrap_or(path);
            (owners.iter().filter(|(n, _)| n == first))
                .min_by_key(|(_, module)| *module != own)
                .map(|(_, module)| module.clone())
        };
        m.links = links(&m.doc, &find);
        for i in &mut m.items {
            fill(i, &find);
        }
    }
}

fn fill(i: &mut DocItem, find: &dyn Fn(&str) -> Option<String>) {
    i.links = links(&i.doc, find);
    for member in &mut i.members {
        fill(member, find);
    }
}

fn links(doc: &str, find: &dyn Fn(&str) -> Option<String>) -> Vec<DocLink> {
    let mut out: Vec<DocLink> = Vec::new();
    let mut rest = doc;
    while let Some(at) = rest.find("[`") {
        rest = &rest[at + 2..];
        let Some(end) = rest.find("`]") else { break };
        let text = &rest[..end];
        rest = &rest[end + 2..];
        let target = rest.strip_prefix('(').and_then(|r| r.split_once(')'));
        let path = (target.map(|(p, _)| p))
            .filter(|p| {
                p.chars()
                    .all(|c| c.is_alphanumeric() || c == '.' || c == '_')
            })
            .unwrap_or(text);
        let Some(module) = find(path) else { continue };
        let l = DocLink {
            text: text.to_string(),
            path: path.to_string(),
            module,
            anchor: path.to_string(),
        };
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

impl cpl_base::show::Show for DocModule {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        use cpl_base::log::Val;
        out.field("name", Val::Text(self.name.clone()));
        out.count("items", self.items.len());
    }
}
