//! Signature help: the signature of the call whose argument list holds the cursor, and the
//! parameter there (editor/features/signature.md).
use cpl_diag::Span;
use cpl_driver::host;

/// What signature help shows at a cursor (core.md §8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignatureHelp {
    pub signatures: Vec<Signature>,
    pub active_signature: u32,
    /// The parameter the cursor's argument goes to; `None` for a fn with none.
    pub active_param: Option<u32>,
}

/// One callee's signature: its head as declared, and where each parameter the call writes is
/// in it (a method call's `self` is written before the `(`, so it is not one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub label: String,
    pub params: Vec<Span>,
    pub docs: Option<String>,
}

/// The help at `at`: none off a call's argument list, and where its callee resolved to nothing
/// or to no fn, as its diagnostic says why.
pub(crate) fn help(text: &str, names: &[host::Indexed], at: u32) -> Option<SignatureHelp> {
    let call = host::call_at(text, at)?;
    let shown = names.iter().find(|n| n.at == call.callee)?.shown.clone()?;
    let (label, all) = host::call_signature(&shown.title)?;
    let skip = usize::from(call.method && all.first().is_some_and(|(_, is_self)| *is_self));
    let params: Vec<Span> = all.iter().skip(skip).map(|(s, _)| *s).collect();
    let named = |s: &Span| {
        let p = label.get(s.start as usize..s.end as usize).unwrap_or("");
        let name = p.split(':').next().unwrap_or("").split_whitespace().last();
        name.map(str::to_string)
    };
    let by_label = (call.label.as_ref())
        .and_then(|l| params.iter().position(|s| named(s).as_ref() == Some(l)));
    let last = params.len().checked_sub(1);
    let active = by_label.or(last.map(|l| call.arg.min(l)));
    Some(SignatureHelp {
        signatures: vec![Signature {
            label,
            params,
            docs: shown.docs.clone(),
        }],
        active_signature: 0,
        active_param: active.map(|a| a as u32),
    })
}
