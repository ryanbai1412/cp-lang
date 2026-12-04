//! A literal-union type, `'+' | '-'` or `"add" | "del"`: a payload-free enum whose variants are
//! the literals, so it reads and prints them, and `match` is exhaustive over them (R02.2.2). Its
//! name is the union as written, which no source name can be.
use crate::decls::forms::{EnumForm, VariantForm};
use crate::sym::Syms;
use cpl_syntax::ast::{self, AstNode};
use cpl_syntax::{literal, TokenKind};

/// The enum's name and its variants' values, in order, for a union of `Char` and `Str` literals.
pub fn union_of(l: &ast::LiteralType) -> Option<(String, Vec<String>)> {
    let toks: Vec<_> = l.literals().filter(|t| !t.kind().is_trivia()).collect();
    let mut values: Vec<String> = Vec::new();
    for t in &toks {
        let text = t.text();
        let v = if t.kind() == TokenKind::Char {
            literal::char_value(text)?.to_string()
        } else if t.kind() == TokenKind::Str {
            literal::unescape(text.strip_prefix('"')?.strip_suffix('"')?)
        } else {
            return None;
        };
        if !values.contains(&v) {
            values.push(v);
        }
    }
    let name = toks
        .iter()
        .map(|t| t.text())
        .collect::<Vec<_>>()
        .join(" | ");
    Some((name, values))
}

/// Whether `name` is a literal union's.
pub fn is_union_name(name: &str) -> bool {
    name.starts_with(['\'', '"'])
}

/// Each literal union `node` writes, once by name, as its enum.
pub(crate) fn enums_in(node: &cpl_syntax::SyntaxNode, syms: &mut Syms) -> Vec<EnumForm> {
    let mut out: Vec<EnumForm> = Vec::new();
    for l in node.descendants().filter_map(ast::LiteralType::cast) {
        let Some((name, values)) = union_of(&l) else {
            continue;
        };
        let name = syms.intern(&name);
        if out.iter().any(|e| e.name == name) {
            continue;
        }
        let span = l.syntax().span();
        let variants = (values.iter())
            .map(|v| VariantForm {
                name: syms.intern(v),
                name_span: span,
                attrs: Vec::new(),
                fields: Vec::new(),
                span,
            })
            .collect();
        out.push(EnumForm {
            name,
            public: false,
            attrs: Vec::new(),
            generics: Vec::new(),
            variants,
            methods: Vec::new(),
            span,
        });
    }
    out
}
