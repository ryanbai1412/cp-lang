# Polish pass

Owner: site. A polish pass walks the small learning tasks a contestant meets on cp-lang.org
(find an item, read its entry, edit in the browser, fix an error) and removes every
friction at its cause. The acceptance run (`research/acceptance/PROTOCOL.md`) judges the
whole contest attempt; a pass judges the tasks inside it at the grain Ryan hits them.

Kick one off with the Devin playbook "CP Lang polish pass" or by pointing an agent at this file.

## The loop

1. **Inbox.** Import new reports (Ryan's notes, issues, acceptance rows on `try`/`understand`)
   as findings in a run file, one per report, quoting it.
2. **Walk.** A cold walker does every task in [catalog.toml](catalog.toml) on the live site,
   in a real browser at 1280 px and 390 px, light and dark theme. Cold means the site and
   its links only: no repo, no prior runs. It records every friction, including ones off its task.
3. **Rank.** `uv run python research/polish/ledger.py` merges runs into
   `plan/product/POLISH.md`, grouped by `cause`.
4. **Fix by cause.** Take the largest open cause and make the fix that removes the class,
   not the instance. Name the rule in the guideline checklist it belongs to
   (`handbook/guidelines/*-checklist.md`), with reason and example.
5. **Lock it in.** The fix lands with the check that would have caught it, over the whole
   surface where it can be: a missing example on one std page becomes a lint over every
   page, a missed query a row in a query set with a score; a single regression case only
   when no whole-surface check fits. A walk samples; the check covers what no task visits.
   Mark the finding `"status": "fixed"` with the commit in a later run. A task that a check
   now covers gets `check = "<path>"` in the catalog.
6. **Grow the catalog.** Every finding that no task covered becomes a task.

A pass ends when every open finding is fixed or logged as a decision (`decisions.md`,
`Ryan to review` for new syntax or a new kind of value), and a re-walk finds nothing worse
than a hesitation.

## Findings

One JSON file per walk, `runs/<YYYY-MM-DD>-<n>-<who>.json`, `n` counting the day's runs so later runs sort last:

```json
{"date": "2026-12-30", "who": "ryan", "site_commit": "c0f964a1",
 "findings": [{"id": "counter-not-found-from-bag", "task": "find-hash-multiset",
   "surface": "search", "cause": "find", "kind": "hesitation", "minutes_lost": 5,
   "summary": "looked for bag, wanted its hash version, couldn't find Counter",
   "evidence": "search 'hash bag' on /docs: no Counter in the results"}]}
```

- `surface`: `search`, `reference`, `learn`, `editor`, `diagnostics`, `site`, `language`.
- `cause` (one general fix each): `find` (can't find it), `explain` (the page doesn't answer it),
  `link` (a name that isn't a link, a thing that doesn't render), `error` (a message or hover
  that doesn't explain), `semantics` (the language or std surprised), `editor` (editing
  differs from a standard editor), `speed` (slow or no loading state), `missing` (a feature
  that isn't there).
- `kind`: as in the acceptance run: `blocker`, `workaround`, `non-idiomatic`, `hesitation`.
- `id` is a stable slug; a later run reuses it to confirm, update or close the finding
  (`"status": "fixed"`, `"fix": "<commit>"`).
- Evidence reproduces it without the transcript: the URL, the query, the keys, the snippet.
