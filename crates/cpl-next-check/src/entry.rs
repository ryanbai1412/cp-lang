//! A test's build (R06.4.17): the shape a `@test` fn has, and the error for a test the program
//! does not have.

use super::*;
use cpl_next_ir::ids::SourceId;

/// The error for a test the tool asks for that the program does not have.
pub(super) fn no_test(name: &str) -> Msg {
    let text = cpl_diag::msgs::ir::UNRESOLVED_NAME_NO_TEST_FN_NAMED.say(&[&name]);
    Msg::verdict(cpl_diag::codes::UNRESOLVED_NAME, text)
}

/// E0328 for `@test` fn `f`, named at `at`, when it takes a parameter or returns a value:
/// `cpl test` calls it with no arguments and keeps no result.
pub(super) fn misshapen(
    f: &decls::FnDecl,
    at: &SourceId,
    show: impl Fn(&Ty) -> String,
) -> Option<Msg> {
    use cpl_diag::msgs::check::{BAD_TOOL_FN_HELP, BAD_TOOL_FN_RETURNS, BAD_TOOL_FN_TAKES};
    // The decorator and the `cpl` subcommand that runs its fns share a name.
    let tool = cpl_next_syntax::grammar::Decorator::Test.name();
    // A free fn's `self` is a parameter too, kept apart because it names the type extended.
    let param = f
        .self_ty
        .as_ref()
        .map(|_| f.self_name.as_str())
        .or(f.params.first().map(|p| p.name.as_str()));
    let text = match (param, &f.ret) {
        (Some(p), _) => BAD_TOOL_FN_TAKES.say(&[&tool, &f.name, &p, &tool]),
        (None, Ty::Unit) => return None,
        (None, ret) => BAD_TOOL_FN_RETURNS.say(&[&tool, &f.name, &show(ret), &tool]),
    };
    Some(Msg {
        help: Some(BAD_TOOL_FN_HELP.say(&[&tool])),
        ..Msg::at(at.clone(), Msg::verdict(cpl_diag::codes::BAD_TOOL_FN, text))
    })
}
