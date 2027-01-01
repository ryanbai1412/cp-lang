//! Signature help: the signature of the call whose argument list holds the cursor, and the
//! parameter there (editor/features/signature.md).
use cpl_diag::Span;
use cpl_driver::host;

/// What signature help shows at a cursor (core.md §8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureHelp {
    pub signatures: Vec<Signature>,
    pub active_signature: u32,
}

/// One callee's signature: its head as declared, and where each parameter the call writes is
/// in it (a method call's `self` is written before the `(`, so it is not one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub label: String,
    pub params: Vec<Span>,
    pub docs: Option<String>,
    /// The parameter the cursor's argument goes to: the one its label names, else the one at
    /// its position, the last past the end; `None` for a fn with none, or with no parameter of
    /// that label.
    pub active_param: Option<u32>,
}

/// The help at `at`: none off a call's argument list, and where its callee resolved to nothing
/// or to no fn, as its diagnostic says why. The fn the call resolves to comes first, then the
/// other overloads of its name (signature.md §1). The active one is the first that can take the
/// argument the cursor is in, which a `(` or `,` before it says is coming; the first when none
/// can.
pub fn help(
    root: &crate::Tree,
    text: &str,
    names: &[host::Indexed],
    at: u32,
) -> Option<SignatureHelp> {
    let call = crate::call::call_at(root, text, at)?;
    let callee = names.iter().find(|n| n.at == call.callee)?;
    let others = callee.overloads.iter().flat_map(|o| o.iter());
    let shown = std::iter::once(callee.shown.as_ref()?).chain(others);
    let (signatures, takes): (Vec<Signature>, Vec<bool>) =
        shown.filter_map(|s| signature(&call, s)).unzip();
    let active = takes.iter().position(|&t| t).unwrap_or(0);
    (!signatures.is_empty()).then_some(SignatureHelp {
        signatures,
        active_signature: active as u32,
    })
}

/// What `call` shows of a callee `shown` is, with the parameter its cursor is at, and whether
/// the callee can take the argument there.
fn signature(call: &crate::call::CallAt, shown: &host::Shown) -> Option<(Signature, bool)> {
    let head = crate::call::call_signature(&shown.title)?;
    let all = head.written(call.method);
    let params: Vec<Span> = all.iter().map(|p| p.span).collect();
    let positional: Vec<usize> = (0..all.len()).filter(|&i| !all[i].named_only).collect();
    let active = match &call.label {
        Some(l) => all.iter().position(|p| head.name(p) == Some(l.as_str())),
        None => (positional.len().checked_sub(1)).map(|last| positional[call.arg.min(last)]),
    };
    // With no label yet, the argument may still take a label-only parameter's.
    let takes = !head.listed
        || match &call.label {
            Some(_) => active.is_some(),
            None => call.arg < positional.len() || all.iter().any(|p| p.rest || p.named_only),
        };
    let signature = Signature {
        label: head.label,
        params,
        docs: shown.docs.as_deref().map(crate::plain::hover),
        active_param: active.map(|a| a as u32),
    };
    Some((signature, takes))
}
