from collections import Counter
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import answer_inventory as inventory


class Inventory(unittest.TestCase):
    def test_a_probe_cannot_supply_its_own_contract(self):
        observed = Counter(ok=9)
        self.assertEqual(inventory.status(False, observed), "undesigned")
        self.assertEqual(inventory.status(True, Counter()), "unreached")
        self.assertEqual(inventory.status(True, observed), "passing")
        observed["empty"] += 1
        self.assertEqual(inventory.status(True, observed), "failing")

    def test_new_variants_are_counted_or_fail_closed(self):
        source = "pub enum K {\n First, // a\n /// note\n Second,\n}"
        self.assertEqual(inventory.variants(source, "K"), {"First", "Second"})
        with self.assertRaises(ValueError):
            inventory.variants(source.replace("First", "First(u8)"), "K")

    def test_inventory_does_not_depend_on_corpus_reach(self):
        features = set(inventory.inventory())
        self.assertTrue({"node:DomainDecl", "token:Question", "rule:R02.4.7", "code:E0804"} <= features)
        self.assertIn(("node:DomainDecl", "declaration", "hover"), set(inventory.contracts(features)))
