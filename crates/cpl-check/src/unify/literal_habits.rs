//! A literal another language writes for the wanted type: `"a"` for a `Char`, `{}` for an empty
//! value of a struct made with no arguments (the `char_literal_fix` and `empty_braces` habits).
use super::*;

impl Infer<'_> {
    /// Adds to the mismatch just reported at `span`, where a `Char` goes, the `Char` literal a
    /// one-character string literal there means.
    pub(super) fn char_literal_habit(&mut self, want: &Ty, span: Span) {
        let text = self.text(span);
        let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
        let c = inner.filter(|t| t.chars().count() == 1 && !t.starts_with('\''));
        let (Ty::Char, Some(c)) = (self.shallow(want), c) else {
            return;
        };
        let new = format!("'{c}'");
        let help = cpl_diag::habits::CHAR_LITERAL_FIX.say(&[&new]);
        self.habit_fix(help, new, span);
    }
    /// `{}` where a struct goes that its constructor makes with no argument: Python's empty
    /// dict, `T()` here. Reports it, and says whether it did.
    pub(crate) fn empty_braces(
        &mut self,
        b: &next::BlockExpr,
        want: Option<&Ty>,
        span: Span,
    ) -> bool {
        let Some(wt @ Ty::Struct(s, ..)) = want.map(|w| self.shallow(w)) else {
            return false;
        };
        let sd = self.items.s(s);
        let bare = match sd.ctor {
            Some(f) => self.items.f(f).params.iter().all(|p| p.default.is_some()),
            None => sd.defaults.iter().all(Option::is_some),
        };
        if b.entries().next().is_some() || !bare {
            return false;
        }
        let new = format!("{}()", sd.name);
        let w = self.show(&wt);
        let text = cpl_diag::msgs::check::TYPE_MISMATCH_EXPECTED_FOUND.say(&[&w, &"()"]);
        self.err(span, Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text));
        let help = cpl_diag::habits::EMPTY_BRACES.say(&[&w, &new]);
        self.habit_fix(help, new, span);
        true
    }
    /// Gives the error just reported `help`, and the fix that writes `new` at `span`.
    fn habit_fix(&mut self, help: String, new: String, span: Span) {
        let at = self.b.item.at(span);
        let Some(msg) = self.errors.last_mut() else {
            return;
        };
        msg.help = Some(help);
        msg.fixes.push(cpl_base::msg::Fix {
            title: cpl_diag::habits::WRITE.say(&[&new]),
            edits: vec![(at, new)],
        });
    }
}
