import os
import subprocess
import sys
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import main_red

LOG = """\
2026-11-29T05:30:20Z \x1b[31m        FAIL\x1b[0m [   1.204s] cpl-next::programs programs::a_case_runs
2026-11-29T05:30:21Z     FAIL [   0.010s] (  3/120) cpl-next lib::an_instantiation_that_does_not_end
2026-11-29T05:30:22Z cpp: std-bag/range-view-at-the-edges.cp: trap: R0202: line 5: integer overflow
2026-11-29T05:30:23Z conformance/std-seq/rekey.cp: wrong output
2026-11-29T05:30:24Z compiling std-bag/range-view-at-the-edges.cp ok
2026-11-29T05:30:25Z ok std-graph/fine.cp
2026-11-29T05:30:26Z 1 case research/scoreboard.json records as failing now passes: conformance/x/y.cp
"""


class CasesTest(unittest.TestCase):
    def test_a_red_logs_names_its_failing_cases_once_each(self):
        self.assertEqual(main_red.cases(LOG), [
            "cpl-next::programs programs::a_case_runs",
            "cpl-next lib::an_instantiation_that_does_not_end",
            "std-bag/range-view-at-the-edges.cp",
            "conformance/std-seq/rekey.cp",
            "conformance/x/y.cp"])

    def test_the_body_names_the_tip_the_jobs_and_caps_the_cases(self):
        text = main_red.body("abc1234", "RUN-URL", ["gate (lists@4/16)"], [f"c{i}.cp" for i in range(70)])
        self.assertIn("main is red at abc1234 (RUN-URL)", text)
        self.assertIn("- gate (lists@4/16)", text)
        self.assertIn("- `c59.cp`", text)
        self.assertNotIn("c60.cp", text)
        self.assertIn("and 10 more", text)


class NoticeTest(unittest.TestCase):
    def test_no_gh_or_a_green_main_prints_nothing(self):
        with mock.patch.object(main_red, "open_issue", side_effect=FileNotFoundError("gh")):
            self.assertEqual(main_red.notice(), "")
        with mock.patch.object(main_red, "open_issue", side_effect=subprocess.TimeoutExpired("gh", 10)):
            self.assertEqual(main_red.notice(), "")
        with mock.patch.object(main_red, "open_issue", return_value=None):
            self.assertEqual(main_red.notice(), "")

    def test_an_open_issue_is_printed_with_its_url(self):
        issue = {"url": "ISSUE-URL", "body": main_red.body("abc1234", "u", ["j"], ["a/b.cp"])}
        with mock.patch.object(main_red, "open_issue", return_value=issue):
            out = main_red.notice()
        self.assertTrue(out.startswith("NOTE: main is red (ISSUE-URL)"))
        self.assertIn("main is red at abc1234", out)


if __name__ == "__main__":
    unittest.main()
