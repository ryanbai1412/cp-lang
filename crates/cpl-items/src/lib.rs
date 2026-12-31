//! The new pipeline's first layer (contract 2): the modules a program loads, placed in one
//! offset space, and their declarations: what each name means, without looking inside a
//! body. Every later layer reads what it gives; it reads none of them.

use cpl_ty::ty;
pub mod attrs;
mod cycles;
pub mod decls;
pub mod diag;
pub mod fields;
pub mod items;
mod laws;
pub mod lends;
pub mod lit_union;
pub mod modules;
pub mod names;
pub mod ops;
pub mod paths;
pub mod records;
pub mod scope;
pub mod seed;
mod show;
pub mod sig;
pub mod solve;
pub mod sym;
pub mod syntax_ref;
mod synth;
pub mod views;
pub use decls::Cx;
pub use synth::{jagged, memo_clear_name, memo_key, SynthBody};

/// What a syntax node is, in the user's words, for saying which one is not built.
pub fn kind_name(node: &impl cpl_syntax::ast::AstNode) -> String {
    node.syntax().kind().describe().to_string()
}
