import importlib.util
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(__file__))
spec = importlib.util.spec_from_file_location("compiles", os.path.join(os.path.dirname(__file__), "compiles.py"))
compiles = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compiles)


class NextBench(unittest.TestCase):
    def test_the_shards_cover_every_bench_program_once(self):
        every = compiles.bench_programs()
        self.assertTrue(any(p.startswith("bench/scaling/") for p in every))
        shards = [compiles.bench_programs(f"{n}/16") for n in range(1, 17)]
        self.assertEqual(sorted(p for s in shards for p in s), every)

    def test_cxx_that_g_plus_plus_rejects_fails_and_a_refusal_is_skipped(self):
        with tempfile.TemporaryDirectory() as d:
            for name, body in (("bad", "echo 'int main() { return x; }'"), ("refuses", "exit 1"),
                               ("good", "echo 'int main() { return 0; }'")):
                with open(os.path.join(d, name), "w") as f:
                    f.write(f"#!/bin/sh\n{body}\n")
                os.chmod(os.path.join(d, name), 0o755)
            path = "bench/scaling/dsu.cp"
            self.assertIn("error", compiles.check_next(os.path.join(d, "bad"), "g++", path, d))
            self.assertEqual(compiles.check_next(os.path.join(d, "refuses"), "g++", path, d), "unbuilt")
            self.assertIsNone(compiles.check_next(os.path.join(d, "good"), "g++", path, d))


if __name__ == "__main__":
    unittest.main()
