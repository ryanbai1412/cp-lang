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
/// other overloads of its name (signature.md §1).
pub(crate) fn help(text: &str, names: &[host::Indexed], at: u32) -> Option<SignatureHelp> {
    let call = host::call_at(text, at)?;
    let callee = names.iter().find(|n| n.at == call.callee)?;
    let others = callee.overloads.iter().flat_map(|o| o.iter());
    let shown = std::iter::once(callee.shown.as_ref()?).chain(others);
    let signatures: Vec<Signature> = shown.filter_map(|s| signature(&call, s)).collect();
    (!signatures.is_empty()).then_some(SignatureHelp {
        signatures,
        active_signature: 0,
    })
}

/// What `call` shows of a callee `shown` is, with the parameter its cursor is at.
fn signature(call: &host::CallAt, shown: &host::Shown) -> Option<Signature> {
    let (label, all) = host::call_signature(&shown.title)?;
    let skip = usize::from(call.method && all.first().is_some_and(|p| p.is_self));
    let all = &all[skip..];
    let params: Vec<Span> = all.iter().map(|p| p.span).collect();
    let named = |s: &Span| {
        let p = label.get(s.start as usize..s.end as usize).unwrap_or("");
        let name = p.split(':').next().unwrap_or("").split_whitespace().last();
        name.map(str::to_string)
    };
    let active = match &call.label {
        Some(l) => params.iter().position(|s| named(s).as_ref() == Some(l)),
        None => {
            let positional: Vec<usize> = (0..all.len()).filter(|&i| !all[i].named_only).collect();
            (positional.len().checked_sub(1)).map(|last| positional[call.arg.min(last)])
        }
    };
    Some(Signature {
        label,
        params,
        docs: shown.docs.clone(),
        active_param: active.map(|a| a as u32),
    })
}
