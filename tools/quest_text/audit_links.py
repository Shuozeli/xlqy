#!/usr/bin/env python3
"""Print how many names, maps and cells of the quest texts are links that work.

    uv run python tools/quest_text/audit_links.py           # the numbers
    uv run python tools/quest_text/audit_links.py --rows    # and every mention without a link

Runs `client/crates/core/tests/quest_links.rs`, the test that fails when a data
change breaks a link; its exit code is the exit code here.
"""

import argparse
import os
import re
import subprocess
from pathlib import Path

CLIENT = Path(__file__).resolve().parents[2] / "client"
ROW = re.compile(r"^(NO LINK|LOST)\t")
NOISE = re.compile(r"^(running |test |$)")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--rows", action="store_true", help="print the single mentions too")
    options = parser.parse_args()
    run = subprocess.run(
        ["cargo", "test", "--release", "-p", "xlqy-core", "--test", "quest_links", "--",
         "--nocapture", "--test-threads=1"],
        cwd=CLIENT, env={**os.environ, "CARGO_INCREMENTAL": "0"},
        stdout=subprocess.PIPE, text=True,
    )
    for line in run.stdout.splitlines():
        # libtest prints `test name ... ` in front of the first line of a test.
        line = re.sub(r"^test \S+ \.\.\. ", "", line)
        if (options.rows or not ROW.match(line)) and not NOISE.match(line) and line != "ok":
            print(line)
    return run.returncode


if __name__ == "__main__":
    raise SystemExit(main())
