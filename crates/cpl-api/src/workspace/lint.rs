//! Lint diagnostics shared by reporting and automatic fixes.
use super::{host, Depth, FileApi};
use crate::{Answer, Diagnostic};
use cpl_diag::lint::{Level, Rule};

impl FileApi<'_> {
    /// Full diagnostics plus lint findings for a well-typed file.
    pub fn lint(&self) -> Answer<Vec<Diagnostic>> {
        let mut diagnostics = self.diagnostics(Depth::Full)?;
        if diagnostics
            .iter()
            .any(|d| d.severity == cpl_diag::Severity::Error)
        {
            return Ok(diagnostics);
        }
        if let Some(root) = self.snapshot.ask(|db| host::tree(db, self.id))? {
            let tree = cpl_ide::Tree::new(root);
            let names = self.names()?;
            let settings = self.snapshot.0.settings.get(self.id);
            let scopes = cpl_ide::lint_settings(&tree);
            let mut report = |rule: &Rule, mut warning: Diagnostic| {
                let level = scopes
                    .iter()
                    .rev()
                    .find(|(range, name, _)| range.contains(warning.span) && name == rule.name)
                    .map(|(_, _, level)| *level)
                    .or_else(|| {
                        let project = &settings?.lints;
                        project
                            .get(rule.name)
                            .or_else(|| project.get(rule.group))
                            .copied()
                    });
                match level.unwrap_or(Level::Warn) {
                    Level::Allow => return,
                    Level::Deny => warning.severity = cpl_diag::Severity::Error,
                    Level::Warn => {}
                }
                diagnostics.push(warning);
            };
            for span in cpl_ide::discarded_calls(&tree, names, self.id) {
                let rule = &cpl_diag::lint::DISCARDED_RESULT;
                report(
                    rule,
                    Diagnostic::warning(rule.code, span, "this call discards the return value")
                        .with_help(
                        "use the result, or return nothing if the function only has side effects",
                    ),
                );
            }
            for (span, edit) in cpl_ide::header_tests(&tree, self.text) {
                let rule = &cpl_diag::lint::IS_IN_COND_HEADER;
                let mut warning = Diagnostic::warning(
                    rule.code,
                    span,
                    "use let to bind a pattern in a condition",
                );
                if let Some(edit) = edit {
                    warning.fix("use let and comma-separated guards", span, edit);
                }
                report(rule, warning);
            }
            for span in cpl_ide::shadows(names) {
                report(
                    &cpl_diag::lint::SHADOWS_TOP_LEVEL,
                    Diagnostic::warning(
                        cpl_diag::lint::SHADOWS_TOP_LEVEL.code,
                        span,
                        "this binding hides a top-level let",
                    )
                    .with_help("choose a different local name"),
                );
            }
            for (span, fixable) in cpl_ide::unchanged_vars(&tree, names) {
                let mut warning = Diagnostic::warning(
                    cpl_diag::lint::VAR_NEVER_REASSIGNED.code,
                    span,
                    "this variable never changes",
                )
                .with_help("use let for an immutable binding");
                if fixable {
                    warning.fix("use let", span, "let");
                }
                report(&cpl_diag::lint::VAR_NEVER_REASSIGNED, warning);
            }
            for (name, delete) in cpl_ide::repeated_labels(&tree, self.text) {
                let warning = Diagnostic::warning(
                    cpl_diag::lint::REDUNDANT_ARG_NAME.code,
                    name,
                    "the label already names this value",
                )
                .with_fix("use shorthand", delete, "");
                report(&cpl_diag::lint::REDUNDANT_ARG_NAME, warning);
            }
        }
        Ok(self.snapshot.sorted(diagnostics))
    }
}
