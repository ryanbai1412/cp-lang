import importlib.util
import os
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import signoff_tag as st  # noqa: E402

spec = importlib.util.spec_from_file_location("dr", Path(__file__).with_name("debt-ratchet.py"))
dr = importlib.util.module_from_spec(spec)
spec.loader.exec_module(dr)

TOML = '''[[raise]]
counter = "a"
old = 1
new = 2
why = "old row"

[[frozen]]
patch_id = "p"
sha = "s"
why = "w"

[[raise]]
counter = "b"
old = 3
new = 4
why = "new row"
'''


class SignoffTag(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        (self.root / "plan").mkdir()
        old = tomllib.loads(TOML)["raise"][0]
        (self.root / st.GRANDFATHERED).write_text(f"signed {st.fingerprint('raise', old)} raise a 1 -> 2\n")

    def tearDown(self):
        self.tmp.cleanup()

    def check(self, text, key=""):
        (self.root / "plan/signoffs.toml").write_text(text)
        with mock.patch.dict(os.environ, {"COORDINATOR_SIGNOFF_KEY": key, "CI": ""}):
            return dr.signoffs_untagged(self.root)

    def test_a_new_row_needs_the_coordinators_tag_and_a_forged_one_fails(self):
        self.assertEqual(len(self.check(TOML)), 1)
        tagged, done = st.insert_tags(TOML, tomllib.loads(TOML), "k", lambda k, r: r["counter"] == "b")
        self.assertEqual([r["counter"] for _, r in done], ["b"])
        self.assertEqual(tomllib.loads(tagged)["frozen"][0]["why"], "w")
        self.assertEqual(self.check(tagged, "k"), [])
        self.assertIn("not the coordinator's tag", self.check(tagged, "other")[0])
        forged = tagged.replace("new = 4", "new = 40")
        self.assertIn("not the coordinator's tag", self.check(forged, "k")[0])

    def test_a_grandfathered_row_edited_is_no_longer_grandfathered(self):
        self.assertEqual(len(self.check(TOML.replace('why = "old row"', 'why = "edited"'))), 2)
