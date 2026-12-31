import importlib.util
import os
import tempfile
import unittest

PKGS = "corpus/problems"

spec = importlib.util.spec_from_file_location("sizes", os.path.join(os.path.dirname(__file__), "sizes.py"))
sizes = importlib.util.module_from_spec(spec)
spec.loader.exec_module(sizes)


class Ratchet(unittest.TestCase):
    def test_a_count_grown_fails(self):
        messages, failed = sizes.ratchet({"over_32k": 3, "broken": 0}, {"over_32k": 2, "broken": 0})
        self.assertTrue(failed)
        self.assertIn("over_32k grew from 2 to 3", messages[0])

    def test_counts_held_or_shrunk_pass(self):
        self.assertEqual(sizes.ratchet({"over_32k": 1, "broken": 0}, {"over_32k": 2, "broken": 0}), ([], False))

    def test_a_program_over_the_bar_also_counts_over_the_warning(self):
        got = sizes.counts([(40000, "a.cp")], [(20000, "b.cp")], [("c.cp", "error")])
        self.assertEqual(got, {"over_32k": 1, "over_16k": 2, "broken": 1})

    def test_the_recorded_counts_parse(self):
        self.assertEqual(set(sizes.recorded()), {"over_32k", "over_16k", "broken"})

    def test_there_is_no_oversize_list(self):
        self.assertFalse(os.path.exists(os.path.join(sizes.ROOT, "bench", "oversize.txt")))


class Stale(unittest.TestCase):
    def test_a_binary_older_than_a_source_is_stale(self):
        with tempfile.NamedTemporaryFile() as f:
            os.utime(f.name, (0, 0))
            self.assertIsNotNone(sizes.stale(f.name))

    def test_a_missing_binary_is_stale(self):
        self.assertIn("missing", sizes.stale("/nonexistent/cpl"))

    def test_a_binary_newer_than_every_source_is_current(self):
        with tempfile.NamedTemporaryFile() as f:
            os.utime(f.name, (4e9, 4e9))
            self.assertIsNone(sizes.stale(f.name))


class Programs(unittest.TestCase):
    def test_every_corpus_port_spec_and_dream_is_walked(self):
        walked = set(sizes.programs())
        for p in sizes.problems():
            for f in (p.port, p.spec, p.dream):
                if f:
                    self.assertIn(os.path.relpath(f, sizes.ROOT), walked)


if __name__ == "__main__":
    unittest.main()
