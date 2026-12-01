//! Where the driver says what an instance's answer says.

use cpl_next_decls::diag;
use cpl_next_link as inst;

/// What an instance's answer says, said at the call that chose its type arguments: the user
/// can fix that call or the type, not the generic fn it reaches (R08.2.13).
pub(crate) fn at_call(
    items: &dyn cpl_next_decls::views::Signatures,
    via: &inst::Via,
    msgs: &[diag::Msg],
) -> Vec<diag::Msg> {
    let Some(at) = &via.at else {
        return msgs.to_vec();
    };
    let names: Vec<&str> = (via.through.iter())
        .map(|g| items.f(*g).name.as_str())
        .collect();
    let label = format!("this call reaches `{}` at these types", names.join("` → `"));
    let inside = format!("in `{}`", names.last().copied().unwrap_or_default());
    let at_call = |mut m: diag::Msg| {
        if let Some(was) = m.at.replace(at.clone()) {
            m.labels.push((was, inside.clone()));
        }
        m.labels.insert(0, (at.clone(), label.clone()));
        m
    };
    msgs.iter().cloned().map(at_call).collect()
}
