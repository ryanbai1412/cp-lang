#!/usr/bin/env python3
"""The coordinator's step: tag plan/signoffs.toml's untagged [[raise]]/[[recount]] rows with
an HMAC keyed by COORDINATOR_SIGNOFF_KEY (from the environment, else asked for), so CI can tell
the coordinator's rows from a lane's. Lanes never hold the key.

    uv run python scripts/sign-row.py [--counter NAME] [--sha SHA] [--dry]

With no filter it tags every untagged row that is not grandfathered as `signed`; a row it tags
leaves plan/signoffs-grandfathered.txt's `awaiting` list."""
import argparse
import getpass
import os
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import signoff_tag as st  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
SIGNOFFS = ROOT / "plan/signoffs.toml"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--counter")
    ap.add_argument("--sha", help="a prefix of the row's sha or patch_id")
    ap.add_argument("--dry", action="store_true", help="list the rows it would tag")
    a = ap.parse_args()
    text = SIGNOFFS.read_text(encoding="utf-8")
    rows = tomllib.loads(text)
    gf = st.path(ROOT)
    signed, _ = st.grandfathered(gf.read_text() if gf.is_file() else "")

    def want(kind, row):
        return (st.fingerprint(kind, row) not in signed
                and (not a.counter or row.get("counter") == a.counter)
                and (not a.sha or str(row.get("sha") or row.get("patch_id") or "").startswith(a.sha)))

    key = "x" if a.dry else (os.environ.get("COORDINATOR_SIGNOFF_KEY") or getpass.getpass("COORDINATOR_SIGNOFF_KEY: "))
    new, tagged = st.insert_tags(text, rows, key, want)
    for kind, row in tagged:
        print(f"{'would tag' if a.dry else 'tagged'} [[{kind}]] {row.get('counter')} {row.get('old')} -> {row.get('new')}")
    if a.dry or not tagged:
        return 0
    SIGNOFFS.write_text(new, encoding="utf-8")
    if gf.is_file():
        gone = {st.fingerprint(k, r) for k, r in tagged}
        gf.write_text("".join(l + "\n" for l in gf.read_text().splitlines()
                              if not (l.startswith("awaiting ") and l.split()[1] in gone)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
