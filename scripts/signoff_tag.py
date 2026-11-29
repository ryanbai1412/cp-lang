"""The coordinator's tag on a plan/signoffs.toml row: an HMAC-SHA256, keyed by
COORDINATOR_SIGNOFF_KEY, over the row's canonical fields. A lane can write
`signed_by = "coordinator"`; it cannot write the tag (23:00 trend audit).
`scripts/sign-row.py` writes tags; debt-ratchet's signoffs_untagged checks them."""
import hashlib
import hmac
import json
import re
from pathlib import Path

KINDS = ("raise", "recount")
GRANDFATHERED = "plan/signoffs-grandfathered.txt"


def canonical(kind: str, row: dict) -> bytes:
    """Every field of the row but its tag, with its kind: counter, old, new, ids, sha or
    patch_id, why, who signed and when."""
    fields = {"kind": kind, **{k: v for k, v in row.items() if k != "hmac"}}
    return json.dumps(fields, sort_keys=True, separators=(",", ":"), default=str).encode()


def fingerprint(kind: str, row: dict) -> str:
    return hashlib.sha256(canonical(kind, row)).hexdigest()[:16]


def tag(key: str, kind: str, row: dict) -> str:
    return hmac.new(key.encode(), canonical(kind, row), hashlib.sha256).hexdigest()


def grandfathered(text: str) -> tuple[set[str], set[str]]:
    """The rows written before tags (`signed <fp>`), and those that claimed no signer and wait
    for the coordinator's tag or a revert (`awaiting <fp>`). The file only shrinks."""
    signed, awaiting = set(), set()
    for line in text.splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[0] in ("signed", "awaiting"):
            (signed if parts[0] == "signed" else awaiting).add(parts[1])
    return signed, awaiting


def insert_tags(text: str, rows: dict, key: str, want=lambda kind, row: True) -> tuple[str, list[tuple[str, dict]]]:
    """`text` with `hmac = "<tag>"` added to each untagged row of `KINDS` that `want` picks;
    `rows` is `text` parsed. The n-th `[[kind]]` header opens the n-th row of that kind."""
    lines = text.splitlines(keepends=True)
    seen = {k: -1 for k in KINDS}
    signed, out, block = [], [], None
    for line in lines + ["[[end]]\n"]:
        head = re.match(r"\s*\[\[(\w+)\]\]\s*$", line) or re.match(r"\s*\[(\w+)\]\s*$", line)
        if head:
            if block is not None:
                kind, row, body = block
                end = len(body)
                while end and not body[end - 1].strip():
                    end -= 1
                if "hmac" not in row and want(kind, row):
                    body.insert(end, f'hmac = "{tag(key, kind, row)}"\n')
                    signed.append((kind, row))
                out.extend(body)
                block = None
            if head.group(1) in KINDS and line.lstrip().startswith("[["):
                k = head.group(1)
                seen[k] += 1
                block = (k, rows[k][seen[k]], [line])
                continue
        if line == "[[end]]\n":
            break
        (block[2] if block is not None else out).append(line)
    return "".join(out), signed


def path(root: Path) -> Path:
    return root / GRANDFATHERED
