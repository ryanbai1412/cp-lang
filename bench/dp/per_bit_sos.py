"""Time the original per-bit superset SOS against direct C++17."""

import argparse
import random
import statistics
import subprocess
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXPECTED = {12: b"2064077", 20: b"3662993"}
TIMEOUT = 20


def generate(path, k):
    # The quick case uses the low 12 bits of the same two arrays.
    rng = random.Random(1412)
    n = 200_000
    mask = (1 << k) - 1
    with path.open("w") as out:
        print(1, file=out)
        print(n, k, file=out)
        for _ in range(2):
            print(" ".join(str(rng.getrandbits(20) & mask) for _ in range(n)), file=out)


def build(source, binary):
    subprocess.run(["g++", "-std=c++17", "-O2", source, "-o", binary], check=True)


def measure(binary, path, expected):
    with path.open("rb") as data:
        start = time.perf_counter()
        result = subprocess.run(
            [binary], stdin=data, stdout=subprocess.PIPE, check=True, timeout=TIMEOUT
        )
        elapsed = time.perf_counter() - start
    if result.stdout.strip() != expected:
        raise SystemExit(f"{binary.name}: expected {expected!r}, got {result.stdout[:100]!r}")
    return elapsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--k", type=int, choices=EXPECTED, default=12)
    parser.add_argument("--cpp", type=Path, help="use an exported Playground submission")
    args = parser.parse_args()
    expected = EXPECTED[args.k]
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        path = work / "case.in"
        generate(path, args.k)
        cpp = args.cpp
        if cpp is None:
            cpp = work / "generated.cpp"
            with cpp.open("wb") as out:
                subprocess.run(
                    ["cargo", "xtask", "run", HERE / "per_bit_sos.cp", "--release", "--cpp"],
                    cwd=HERE.parents[1], stdout=out, check=True,
                )
        build(HERE / "per_bit_sos_matched.cpp", work / "direct")
        build(cpp, work / "generated")
        print(f"k={args.k}  expected={expected.decode()}  median of 5 runs", flush=True)
        times = {"direct": [], "generated": []}
        for i in range(5):
            for name in (times if i % 2 == 0 else reversed(times)):
                try:
                    elapsed = measure(work / name, path, expected)
                except subprocess.TimeoutExpired:
                    raise SystemExit(f"{name}: timed out after {TIMEOUT}s") from None
                times[name].append(elapsed)
                print(f"run {i + 1}  {name}={elapsed:.4f}s", flush=True)
        direct = statistics.median(times["direct"])
        generated = statistics.median(times["generated"])
        print(f"direct={direct:.4f}s  generated={generated:.4f}s  ratio={generated / direct:.2f}x")


if __name__ == "__main__":
    main()
