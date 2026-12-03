//! Contextual words: the parser puts each word it reads as a keyword in the tree as a `Word`
//! token, and leaves a name spelled the same an `Ident`.
use crate::ast::{self, AstNode};
use crate::file::NodeKind;
use crate::token::TokenKind;

/// Each `Word` token of `src`'s tree, with the kind of the node holding it.
fn words(src: &str) -> Vec<(NodeKind, String)> {
    let file = crate::parse(src);
    assert_eq!(file.root.text(), src, "lossless");
    (file.root.tokens())
        .filter(|t| t.kind() == TokenKind::Word)
        .map(|t| (t.parent().kind(), t.text().to_string()))
        .collect()
}

#[track_caller]
fn reads(src: &str, want: &[(NodeKind, &str)]) {
    let want: Vec<(NodeKind, String)> = (want.iter()).map(|(k, w)| (*k, w.to_string())).collect();
    assert_eq!(words(src), want, "{src}");
}

#[test]
fn statement_words_are_keywords() {
    use NodeKind as N;
    reads("repeat n:\n    f()\n", &[(N::RepeatStmt, "repeat")]);
    reads("with io(base: 1):\n    f()\n", &[(N::WithStmt, "with")]);
    reads("with io(base: 1)\n", &[(N::WithStmt, "with")]);
    reads("fn f(x: Int):\n    lend mut x\n", &[(N::LendStmt, "lend")]);
    let gen = "fn g(xs: List<Int>) -> yields Int:\n    yield from xs\n";
    reads(gen, &[(N::RetType, "yields"), (N::YieldStmt, "from")]);
    reads("@trusted:\n    f()\n", &[(N::TrustedStmt, "trusted")]);
    // Removed spellings, each reported, are read as the keyword they were.
    reads("loop:\n    f()\n", &[(N::WhileStmt, "loop")]);
    let guard = "fn f(r: ?Int) -> Int:\n    guard let x = r else: return 0\n    x\n";
    reads(guard, &[(N::Error, "guard")]);
    reads("match x:\n    1 => do:\n        f()\n", &[(N::Error, "do")]);
}

#[test]
fn expression_words_are_keywords() {
    use NodeKind as N;
    reads("best max= v\n", &[(N::KeepExpr, "max")]);
    reads("best min= v\n", &[(N::KeepExpr, "min")]);
    reads("let r = 0..n by 2\n", &[(N::RangeExpr, "by")]);
    reads("let r = n by -1\n", &[(N::RangeExpr, "by")]);
    reads("let q = p with x: 1, y: 2\n", &[(N::WithExpr, "with")]);
    reads("let b = x is Some(y)\n", &[(N::IsExpr, "is")]);
    reads("let f = move x => x\n", &[(N::LambdaExpr, "move")]);
    reads(
        "let r = (..e without (u, v))\n",
        &[(N::RecordRest, "without")],
    );
    let intrinsic = "fn f() -> Int = @intrinsic(\"add\")\n";
    reads(intrinsic, &[(N::IntrinsicExpr, "intrinsic")]);
    reads(
        "fn f() -> Int = @cpp(\"1\")\n",
        &[(N::IntrinsicExpr, "cpp")],
    );
}

#[test]
fn type_and_signature_words_are_keywords() {
    use NodeKind as N;
    reads("let s: Str of \"ab\" = t\n", &[(N::AlphabetType, "of")]);
    reads("let y: type_of(x) = x\n", &[(N::TypeOfType, "type_of")]);
    let row = "let r: (..R without (u)) = e\n";
    reads(row, &[(N::RecordTypeField, "without")]);
    reads("move fn f() = 1\n", &[(N::FnDecl, "move")]);
    reads("fn f() uses io = 1\n", &[(N::UsesClause, "uses")]);
    reads(
        "fn f<T>(a: T) -> T where T: Eq = a\n",
        &[(N::WhereClause, "where")],
    );
    reads("fn f(lazy z: Int) = z\n", &[(N::Error, "lazy")]);
    reads("fn f(xs: yields Int) = 1\n", &[(N::Error, "yields")]);
}

#[test]
fn item_words_are_keywords() {
    use NodeKind as N;
    reads("mod m:\n    fn f() = 1\n", &[(N::ModDecl, "mod")]);
    reads(
        "extern fn sqrt(x: Float) -> Float\n",
        &[(N::ExternDecl, "extern")],
    );
    reads(
        "context Io:\n    base: Int\n",
        &[(N::ContextDecl, "context")],
    );
    let law = "trait Op<T>:\n    law assoc(a: T, b: T) where T: Eq = a == b\n";
    reads(law, &[(N::LawDecl, "law"), (N::WhereClause, "where")]);
    reads("use lib.graph.flow as fl\n", &[(N::UseDecl, "as")]);
}

/// A contextual word used as a name is a name: every one of these is an `Ident`.
#[test]
fn a_name_spelled_as_a_word_stays_a_name() {
    let src = "let repeat = by + min(with, is) + x.max + of[from]\nfn where(move: Int, as: Int) = move\nlet uses = f(min: 1, lazy: 2)\nyield from.next()\n";
    assert_eq!(words(src), vec![]);
}

/// The accessors find the words by kind, and the names around them by kind too.
#[test]
fn accessors_read_words_by_kind() {
    let file = crate::parse(
        "fn f() uses io, rng = 1\nuse lib.graph.flow as fl\nlet r = (..e without (u, v))\n",
    );
    let nodes: Vec<_> = file.root.descendants().collect();
    let uses = nodes
        .iter()
        .find_map(|n| ast::UsesClause::cast(n.clone()))
        .unwrap();
    let contexts: Vec<String> = uses.contexts().map(|t| t.text().to_string()).collect();
    assert_eq!(contexts, ["io", "rng"]);
    let import = nodes
        .iter()
        .find_map(|n| ast::UseDecl::cast(n.clone()))
        .unwrap();
    let path: Vec<String> = import.path().map(|t| t.text().to_string()).collect();
    assert_eq!(path, ["lib", "graph", "flow"]);
    assert_eq!(
        import.alias().map(|t| t.text().to_string()).as_deref(),
        Some("fl")
    );
    let rest = nodes
        .iter()
        .find_map(|n| ast::RecordRest::cast(n.clone()))
        .unwrap();
    let removed: Vec<String> = rest
        .removed()
        .iter()
        .map(|t| t.text().to_string())
        .collect();
    assert_eq!(removed, ["u", "v"]);
}
