//! Each card selects checks on the actual diagnostic, repair, warning or trap.
//! Keep an absent repair distinct from one that was tried and passed.
use super::*;

pub(super) struct Card<'a> {
    pub family: &'a str,
    row: &'a str,
    rules: &'a str,
}

impl Card<'_> {
    pub fn fingerprint(&self, text: &str) -> String {
        format!("{:016x}", fnv(&[text.as_bytes(), self.row.as_bytes()]))
    }
}

pub(super) struct Rubric<'a> {
    pub kinds: BTreeMap<&'a str, Card<'a>>,
    pending: BTreeSet<(&'a str, &'a str)>,
    score: Score,
    report: String,
}

impl<'a> Rubric<'a> {
    pub fn parse(text: &'a str) -> Self {
        let mut kinds = BTreeMap::new();
        let mut families = BTreeSet::new();
        let mut pending = BTreeSet::new();
        for row in text.lines().filter(|l| !l.starts_with('#')) {
            let cols: Vec<_> = row.split('\t').collect();
            let &[family, covers, _, _, rules] = cols.as_slice() else {
                panic!("malformed card: {row}");
            };
            assert!(cols.iter().all(|s| !s.trim().is_empty()), "{row}");
            assert!(families.insert(family), "duplicate family: {family}");
            for kind in covers.split(',') {
                let card = Card { family, row, rules };
                assert!(kinds.insert(kind, card).is_none(), "two cards for {kind}");
            }
            for rule in rules.split(',') {
                assert!(pending.insert((family, rule)), "{family}: duplicate {rule}");
            }
        }
        Self {
            kinds,
            pending,
            score: Score::default(),
            report: "family\tcase\trule\tresult\n".into(),
        }
    }

    pub fn record(&mut self, id: &str, output: Option<&Output>, facts: &[(&str, Option<bool>)]) {
        let kind = id.split_once('/').unwrap().0;
        let card = self
            .kinds
            .get(kind)
            .unwrap_or_else(|| panic!("no card for {kind}"));
        for name in card.rules.split(',') {
            let passed = if let Some((_, value)) = facts.iter().find(|(key, _)| *key == name) {
                *value
            } else {
                let output = output.unwrap_or_else(|| panic!("{id}: inapplicable rule {name}"));
                let rule = RULES
                    .iter()
                    .find(|rule| rule.name == name && rule.outputs.contains(&output.family))
                    .unwrap_or_else(|| panic!("{id}: unknown or inapplicable rule {name}"));
                Some((rule.check)(output).is_empty())
            };
            let status = match passed {
                Some(ok) => {
                    self.pending.remove(&(card.family, name));
                    self.score.record(name, id, ok, || card.family.to_owned());
                    if ok {
                        "pass"
                    } else {
                        "fail"
                    }
                }
                None => "no-offer",
            };
            writeln!(self.report, "{}\t{id}\t{name}\t{status}", card.family).unwrap();
        }
    }

    pub fn finish(self) {
        fs::write(repo().join("target/quality/card-results.tsv"), self.report).unwrap();
        assert!(
            self.pending.is_empty(),
            "unexercised card checks: {:?}",
            self.pending
        );
        self.score.finish("rubric");
    }
}

#[test]
fn card_rules_run_on_the_individual_case() {
    let mut cards =
        Rubric::parse("operations\tcall\tHelp\tNo cascade\tfirst-error-no-help,fix-checks");
    let mut output = Output {
        family: Family::Typed,
        seed: "call".into(),
        id: "call/a".into(),
        text: "x()".into(),
        diags: vec![Diagnostic::error(
            cpl_diag::Code("E0302"),
            Span::new(0, 1),
            "wrong type",
        )],
        elsewhere: vec![],
    };
    cards.record("call/a", Some(&output), &[("fix-checks", None)]);
    assert!(cards.pending.contains(&("operations", "fix-checks")));
    output.diags[0].help = Some("use a function".into());
    cards.record("call/b", Some(&output), &[("fix-checks", Some(true))]);
    assert!(cards.pending.is_empty());
    assert_eq!(table(&cards.score.bad), "first-error-no-help\tcall/a\n");
    assert_eq!(cards.score.seen.len(), 3);
}
