//! Lint diagnostics shared by reporting and automatic fixes.
use super::{host, Depth, FileApi};
use crate::{Answer, Diagnostic};
use cpl_diag::lint::{Level, Rule, GROUPS, NAMES, UNKNOWN_LINT};
use cpl_diag::Span;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) struct UnknownSettings {
    path: String,
    text: String,
    keys: Vec<(String, Span)>,
}

pub(super) fn unknown_settings(
    path: PathBuf,
    text: &str,
    table: &[cpl_config::Line<'_>],
) -> Option<Arc<UnknownSettings>> {
    let mut keys = Vec::new();
    let lines = std::cell::OnceCell::new();
    for line in table {
        let Some((name, _)) = line.pair else { continue };
        if name == "memory_mb" || GROUPS.contains(&name) || known(name) {
            continue;
        }
        let index = lines.get_or_init(|| crate::LineIndex::new(text));
        let (lo, hi) = index.line_range(line.line as u32 - 1)?;
        let start = hi - text[lo as usize..hi as usize].trim_start().len() as u32;
        keys.push((
            name.to_string(),
            Span::new(start, start + name.len() as u32),
        ));
    }
    (!keys.is_empty()).then(|| {
        Arc::new(UnknownSettings {
            path: path.to_string_lossy().into_owned(),
            text: text.to_string(),
            keys,
        })
    })
}

fn known(name: &str) -> bool {
    NAMES.binary_search(&name).is_ok()
}

fn unknown_lint(name: &str, span: Span) -> Diagnostic {
    let error = Diagnostic::error(UNKNOWN_LINT.code, span, format!("unknown lint `{name}`"));
    match cpl_diag::closest(name, NAMES.iter().copied()) {
        Some(near) => error.with_help(format!("did you mean `{near}`?")),
        None => error.with_help("check the spelling against the lint catalogue"),
    }
}

// Use the checker's exact edit: a valid bound method has none, and a
// method requiring arguments cannot be repaired by an empty call.
fn parens_rule(d: &Diagnostic, text: &str) -> Option<&'static Rule> {
    use cpl_diag::codes::{NOT_CALLABLE, TYPE_MISMATCH, UNKNOWN_FIELD};
    let [(at, replacement)] = d.fixes.first()?.edits.as_slice() else {
        return None;
    };
    if at.end != d.span.end {
        return None;
    }
    match d.code {
        TYPE_MISMATCH | UNKNOWN_FIELD if at.start == at.end && replacement == "()" => {
            Some(&cpl_diag::lint::MISSING_PARENS)
        }
        NOT_CALLABLE
            if replacement.is_empty()
                && text.get(at.start as usize..at.end as usize)?.trim() == "()" =>
        {
            Some(&cpl_diag::lint::PARENS_ON_O1)
        }
        _ => None,
    }
}

impl FileApi<'_> {
    fn library_lints(&self) -> Answer<&[String]> {
        if let Some(lints) = self.per.library_lints.get() {
            return Ok(lints);
        }
        let names = self.snapshot.ask(|db| {
            host::lint_sources(db, self.id)
                .iter()
                .filter_map(|file| host::tree(db, file))
                .flat_map(|root| cpl_ide::declared_lints(&cpl_ide::Tree::new(root)))
                .collect()
        })?;
        Ok(self.per.library_lints.get_or_init(|| names))
    }

    /// Full diagnostics plus lint findings for a well-typed file.
    pub fn lint(&self) -> Answer<Vec<Diagnostic>> {
        let mut diagnostics = self.diagnostics(Depth::Full)?;
        for diag in &mut diagnostics {
            if diag.code == cpl_diag::codes::UNUSED_VALUE {
                diag.code = cpl_diag::lint::DISCARDED_RESULT.code;
            }
        }
        if let Some(root) = self.snapshot.ask(|db| host::tree(db, self.id))? {
            let tree = cpl_ide::Tree::new(root);
            let settings = self.snapshot.0.settings.get(self.id);
            let scopes = cpl_ide::lint_settings(&tree);
            if diagnostics
                .iter()
                .any(|d| d.severity == cpl_diag::Severity::Error)
            {
                // Keep the type error and its exit status even when the
                // style rule is disabled. Only the lint report uses L0608.
                for d in &mut diagnostics {
                    if let Some(rule) = parens_rule(d, self.text) {
                        if level(&scopes, settings, rule, d.span) != Some(Level::Allow) {
                            d.code = rule.code;
                        }
                    }
                }
                return Ok(diagnostics);
            }
            let names = self.names()?;
            if scopes.iter().any(|s| !known(&s.name)) {
                let library = self.library_lints()?;
                diagnostics.extend(
                    scopes
                        .iter()
                        .filter(|s| !known(&s.name) && !library.contains(&s.name))
                        .map(|s| unknown_lint(&s.name, s.label)),
                );
            }
            let config = self.snapshot.config();
            let findings = self
                .snapshot
                .ask(|db| host::typed_lints(db, self.id, config.judge.clone(), config.checks))?;
            let findings = findings.unwrap_or_else(|e| {
                diagnostics.push(host::internal(&e));
                Vec::new()
            });
            let mut report = |rule: &Rule, mut warning: Diagnostic| {
                let level = level(&scopes, settings, rule, warning.span);
                match level.unwrap_or(Level::Warn) {
                    Level::Allow => return,
                    Level::Deny => warning.severity = cpl_diag::Severity::Error,
                    Level::Warn => {}
                }
                diagnostics.push(warning);
            };
            let mut mutations = std::collections::BTreeSet::new();
            let mut list_reads = std::collections::BTreeSet::new();
            let mut slice_reads = std::collections::BTreeSet::new();
            for (span, fact) in findings {
                let rule = match fact {
                    host::LintFact::Finding(rule) => rule,
                    host::LintFact::Mutation => {
                        mutations.insert(span);
                        continue;
                    }
                    host::LintFact::ListIndex => {
                        list_reads.insert(span);
                        continue;
                    }
                    host::LintFact::SliceIndex => {
                        slice_reads.insert(span);
                        continue;
                    }
                };
                let (message, help) = match rule.code {
                    cpl_diag::codes::CHAIN_WALKED_TWICE => ("this walk repeats the work of a lazy sequence", "collect the sequence once with List(...) and reuse the result"),
                    cpl_diag::codes::MAP_RECOMPUTED => ("each read recomputes this lazy view", "collect the view once with List(...) before reading it repeatedly"),
                    cpl_diag::codes::MUT_GENERATOR_REWALKED => ("this generator already ran with a mutable argument", "keep the result of the first walk to avoid changing the argument again"),
                    _ => ("this comparison tests floats for exact equality", "compare the absolute difference with a tolerance appropriate for the problem"),
                };
                report(
                    rule,
                    Diagnostic::warning(rule.code, span, message).with_help(help),
                );
            }
            for (span, rule) in cpl_ide::accumulations(&tree, names) {
                let (message, help) = if rule.code == cpl_diag::lint::PUSH_LOOP.code {
                    (
                        "this loop only appends to an empty list",
                        "build the list with a comprehension",
                    )
                } else {
                    (
                        "this loop only computes a reduction",
                        "use sum, count, min or max on the sequence",
                    )
                };
                report(
                    rule,
                    Diagnostic::warning(rule.code, span, message).with_help(help),
                );
            }
            for span in cpl_ide::index_only_loops(&tree, names, &list_reads) {
                let rule = &cpl_diag::lint::INDEX_ONLY_LOOP;
                report(
                    rule,
                    Diagnostic::warning(
                        rule.code,
                        span,
                        "this loop uses its index only to read the list",
                    )
                    .with_help("iterate over the list elements directly"),
                );
            }
            for span in cpl_ide::positional_slice_reads(&tree, names, &slice_reads) {
                let rule = &cpl_diag::lint::LITERAL_SLICE_INDEX;
                report(
                    rule,
                    Diagnostic::warning(rule.code, span, "a slice keeps its source's keys")
                        .with_help("use .nth(k) for position k, or iterate over the slice's .keys"),
                );
            }
            for span in cpl_ide::guarded_unwraps(&tree, names) {
                let rule = &cpl_diag::lint::NONE_CHECK_UNWRAP;
                report(
                    rule,
                    Diagnostic::warning(
                        rule.code,
                        span,
                        "this optional is checked and then unwrapped",
                    )
                    .with_help("bind the value with if let or compare the optional directly"),
                );
            }
            for span in cpl_ide::overlapping_assignments(&tree, names, &mutations) {
                let rule = &cpl_diag::lint::SAME_PLACE_READ_WRITE;
                report(
                    rule,
                    Diagnostic::warning(
                        rule.code,
                        span,
                        "the right side changes the place being written",
                    )
                    .with_help("compute the right side in a let before assigning"),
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
            for span in cpl_ide::unread_fields(&tree, names) {
                let rule = &cpl_diag::lint::UNREAD_FIELD;
                report(
                    rule,
                    Diagnostic::warning(rule.code, span, "this field is never read")
                        .with_help("remove the field if the struct does not need it"),
                );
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
            for span in cpl_ide::repeated_literals(&tree, self.lines()) {
                let rule = &cpl_diag::lint::REPEATED_LITERAL;
                report(
                    rule,
                    Diagnostic::warning(
                        rule.code,
                        span,
                        "this large integer appears on several lines",
                    )
                    .with_help("give the value a name with a constant, domain or type alias"),
                );
            }
            let prelude = self.snapshot.ask(host::prelude)?;
            for (span, replacement) in cpl_ide::redundant_imports(&tree, self.text, &prelude) {
                let rule = &cpl_diag::lint::REDUNDANT_PRELUDE_IMPORT;
                let warning = Diagnostic::warning(
                    rule.code,
                    span,
                    "the prelude already provides this import",
                )
                .with_fix("remove redundant imports", span, replacement);
                report(rule, warning);
            }
            for (span, replacement) in cpl_ide::free_folds(&tree, names, self.text) {
                let rule = &cpl_diag::lint::FREE_FOLD;
                let warning = Diagnostic::warning(
                    rule.code,
                    span,
                    "a fold or sort of one sequence reads as its method",
                )
                .with_fix("use method syntax", span, replacement);
                report(rule, warning);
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

impl super::Snapshot {
    /// Resolve each project's settings against all programs in that project.
    pub fn project_lints(&self) -> Answer<Vec<(&str, &str, Vec<Diagnostic>)>> {
        let mut projects = std::collections::BTreeMap::new();
        for (id, settings) in &self.0.settings {
            let Some(config) = settings.unknown.as_deref() else {
                continue;
            };
            let Some(file) = self.file(id) else { continue };
            let (_, keys) = projects
                .entry(config.path.as_str())
                .or_insert_with(|| (config.text.as_str(), config.keys.clone()));
            if !keys.is_empty() {
                let library = file.library_lints()?;
                keys.retain(|(name, _)| !library.contains(name));
            }
        }
        Ok(projects
            .into_iter()
            .filter(|(_, (_, keys))| !keys.is_empty())
            .map(|(path, (text, keys))| {
                let diagnostics = keys
                    .into_iter()
                    .map(|(name, span)| unknown_lint(&name, span))
                    .collect();
                (path, text, diagnostics)
            })
            .collect())
    }
}

fn level(
    scopes: &[cpl_ide::LintSetting],
    settings: Option<&super::ProjectSettings>,
    rule: &Rule,
    span: Span,
) -> Option<Level> {
    scopes
        .iter()
        .rev()
        .find(|s| s.scope.contains(span) && s.name == rule.name)
        .map(|s| s.level)
        .or_else(|| {
            let project = &settings?.lints;
            project
                .get(rule.name)
                .or_else(|| project.get(rule.group))
                .copied()
        })
}

impl FileApi<'_> {
    pub(super) fn checked(&self, db: &cpl_db::db::Db) -> Vec<(super::Stage, Diagnostic)> {
        let config = self.snapshot.config();
        let mut diagnostics = host::checked(db, self.id, config.judge.clone(), config.checks);
        if diagnostics
            .iter()
            .any(|(_, d)| d.code == cpl_diag::codes::UNUSED_VALUE)
        {
            let Some(root) = host::tree(db, self.id) else {
                return diagnostics;
            };
            let scopes = cpl_ide::lint_settings(&cpl_ide::Tree::new(root));
            let settings = self.snapshot.0.settings.get(self.id);
            diagnostics.retain_mut(|(_, diag)| {
                if diag.code != cpl_diag::codes::UNUSED_VALUE {
                    return true;
                }
                match level(
                    &scopes,
                    settings,
                    &cpl_diag::lint::DISCARDED_RESULT,
                    diag.span,
                ) {
                    Some(Level::Allow) => return false,
                    Some(Level::Deny) => diag.severity = cpl_diag::Severity::Error,
                    _ => {}
                }
                true
            });
        }
        diagnostics
    }
}
