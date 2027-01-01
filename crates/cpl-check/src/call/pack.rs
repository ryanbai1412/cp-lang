//! A call's `..xs` parameter: the arguments it gathers into one tuple or record (R06.1.5).
use super::*;

impl Infer<'_> {
    /// The arguments past the others gathered into the one `..xs` parameter takes: a
    /// tuple when positional, a record when named, in written order (R06.1.5, decision 324).
    pub(super) fn pack_variadic(
        &mut self,
        args: &[CallArg],
        formals: &[Formal<'_>],
        span: Span,
    ) -> Option<Vec<CallArg>> {
        let at = formals.iter().position(|f| f.variadic)?;
        let v = &formals[at];
        let fixed: Vec<&Formal> = formals.iter().filter(|f| !f.variadic).collect();
        let mut positional = formals[..at].iter().filter(|f| !f.named_only).count();
        let (mut out, mut tuple, mut record) = (Vec::new(), Vec::new(), Vec::new());
        // The pack takes the place of its arguments when they are written together, or
        // follows the positional arguments before it when there are none, so a call keeps
        // its written order and nothing is computed ahead of it (R05.11).
        let (mut place, mut split) = (None, false);
        let mut empty_place = 0;
        for a in args {
            let member = match &a.label {
                None if positional > 0 => {
                    positional -= 1;
                    out.push(a.clone());
                    empty_place = out.len();
                    continue;
                }
                None => &mut tuple,
                Some(n) if fixed.iter().any(|f| f.label == n) => {
                    out.push(a.clone());
                    continue;
                }
                Some(_) => &mut record,
            };
            member.push(a.clone());
            split |= place.is_some_and(|p| p != out.len());
            place.get_or_insert(out.len());
        }
        let at = (tuple.iter().chain(&record))
            .map(CallArg::value_at)
            .reduce(|a, b| Span::new(a.start, b.end))
            .unwrap_or(span);
        let one = tuple.len() + record.len() == 1;
        let mut packed = match (tuple.is_empty(), record.is_empty()) {
            (_, true) => self.nest_parts(tuple, at),
            (true, false) => {
                let names =
                    crate::records::pack_labels(record.iter().filter_map(|a| a.label.as_deref()));
                let callee = crate::records::name(&names);
                self.call_named(CalleeName::unwritten(&callee), &[], &record, at, None)
            }
            (false, false) => {
                self.err(
                    at,
                    Msg::verdict(
                        cpl_diag::codes::WRONG_ARG_COUNT,
                        format!(
                            "`..{}` takes positional or named arguments, not both",
                            v.label
                        ),
                    ),
                );
                self.nest_parts(tuple, at)
            }
        };
        // The pack is unwritten: around one argument it spans the call, so the argument's own
        // node stays the one its text names.
        if one {
            packed.span = span;
        }
        let place = match (place, split) {
            (Some(p), false) => p,
            (Some(_), true) => out.len(),
            (None, _) => empty_place,
        };
        out.insert(place, CallArg::held(Some(v.label.to_string()), packed, at));
        Some(out)
    }
}
