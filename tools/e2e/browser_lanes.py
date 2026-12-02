#!/usr/bin/env python3
"""Run browser E2E jobs in parallel lanes, one headless Chromium per lane.

A browser profile runs one live game at a time (a second game tab on the same
origin never starts), so parallel suites need separate browsers. Each lane
gets its own container from tools/e2e/headless-chrome.sh on its own loopback
port (9225, 9227, ...; the default browser on 9223 is never touched), plus
its own evidence and Pwright directories. A lane runs its jobs one
after another; idle lanes take the next job from a shared queue.

    tools/e2e/browser_lanes.py -j 2 --out artifacts/lanes \\
      --job 'reconnect=cargo test --release -p xlqy3-server --features test-world-harness --test production_e2e reconnect -- --ignored --test-threads=1' \\
      --job 'cash_shop=cargo test --release -p xlqy3-server --features test-world-harness --test cash_shop_pwright_e2e -- --ignored --test-threads=1'

Jobs may also come from a file (--jobs FILE, one `label=command` per line;
blank lines and `#` comments are skipped). Build the test binaries before you
start the lanes, or the lanes queue up behind cargo's build lock.

Each job runs through `sh -c` with these variables set:
  XLQY_CDP_URL           http://127.0.0.1:<lane port>
  XLQY_E2E_CHROME_PORT   the lane port (9225, 9227, ...)
  XLQY_E2E_CHROME_NAME   the lane's container name
  XLQY_BROWSER_OUTPUT    <out>/<label>
  XLQY_PWRIGHT_WORK_DIR  <out>/<label>/pwright
  XLQY_E2E_LANE          the lane number, from 1

The exit status is 0 only when every job succeeds. See
docs/e2e-headless-chrome.md.
"""

from __future__ import annotations

import argparse
import os
import queue
import re
import subprocess
import sys
import threading
import time
from pathlib import Path

LAUNCHER = Path(__file__).resolve().parent / "headless-chrome.sh"
FIRST_PORT = 9225
LABEL = re.compile(r"^[A-Za-z0-9_.-]+$")


def parse_job(text: str) -> tuple[str, str]:
    label, sep, command = text.partition("=")
    label, command = label.strip(), command.strip()
    if not sep or not command or not LABEL.match(label):
        raise argparse.ArgumentTypeError(f"expected label=command with a [A-Za-z0-9_.-] label: {text!r}")
    return label, command


def lane_env(lane: int) -> dict[str, str]:
    port = FIRST_PORT + 2 * (lane - 1)
    name = f"xlqy-e2e-chrome-lane{lane}"
    return {
        "XLQY_CDP_URL": f"http://127.0.0.1:{port}",
        "XLQY_E2E_CHROME_PORT": str(port),
        "XLQY_E2E_CHROME_NAME": name,
        "XLQY_E2E_LANE": str(lane),
    }


def launcher(env: dict[str, str], *args: str) -> subprocess.CompletedProcess:
    return subprocess.run([str(LAUNCHER), *args], env=env, capture_output=True, text=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("-j", "--lanes", type=int, default=2, help="parallel browsers (default 2)")
    parser.add_argument("--out", type=Path, required=True, help="evidence root, one directory per job")
    parser.add_argument("--job", action="append", type=parse_job, default=[], metavar="LABEL=COMMAND")
    parser.add_argument("--jobs", type=Path, help="file of label=command lines")
    parser.add_argument("--keep-lanes", action="store_true", help="leave the lane containers running")
    args = parser.parse_args()

    jobs = list(args.job)
    if args.jobs:
        for line in args.jobs.read_text().splitlines():
            if line.strip() and not line.lstrip().startswith("#"):
                jobs.append(parse_job(line))
    labels = [label for label, _ in jobs]
    if not jobs:
        parser.error("no jobs: pass --job or --jobs")
    if len(set(labels)) != len(labels):
        parser.error("job labels must be unique")
    if args.lanes < 1:
        parser.error("-j must be at least 1")
    lanes = min(args.lanes, len(jobs))
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)

    base = {k: v for k, v in os.environ.items() if k != "XLQY_CDP_URL"}
    envs = {lane: {**base, **lane_env(lane)} for lane in range(1, lanes + 1)}
    for lane, env in envs.items():
        started = launcher(env, "start")
        if started.returncode != 0:
            sys.stderr.write(f"lane {lane}: browser did not start\n{started.stderr}")
            return 1
        launcher(env, "close-pages")
        print(f"lane {lane}: {started.stdout.strip()}", flush=True)

    pending: queue.Queue[tuple[str, str]] = queue.Queue()
    for job in jobs:
        pending.put(job)
    results: dict[str, tuple[int, int, float]] = {}
    lock = threading.Lock()

    def work(lane: int) -> None:
        while True:
            try:
                label, command = pending.get_nowait()
            except queue.Empty:
                return
            job_dir = out / label
            job_dir.mkdir(parents=True, exist_ok=True)
            env = {
                **envs[lane],
                "XLQY_BROWSER_OUTPUT": str(job_dir),
                "XLQY_PWRIGHT_WORK_DIR": str(job_dir / "pwright"),
            }
            started = time.monotonic()
            with open(job_dir / "job.log", "w") as log:
                code = subprocess.run(["sh", "-c", command], env=env, stdout=log, stderr=subprocess.STDOUT).returncode
            elapsed = time.monotonic() - started
            # A job that leaves a game tab open would slow the next one down.
            launcher(envs[lane], "close-pages")
            with lock:
                results[label] = (lane, code, elapsed)
                print(f"lane {lane}: {label} {'ok' if code == 0 else f'FAILED ({code})'} in {elapsed:.0f}s", flush=True)

    wall = time.monotonic()
    threads = [threading.Thread(target=work, args=(lane,)) for lane in envs]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    wall = time.monotonic() - wall

    if not args.keep_lanes:
        for env in envs.values():
            launcher(env, "stop")
    failed = [label for label in labels if results[label][1] != 0]
    serial = sum(elapsed for _, _, elapsed in results.values())
    print(f"{len(jobs)} jobs on {lanes} lane(s): {len(jobs) - len(failed)} ok, {len(failed)} failed; "
          f"{wall:.0f}s wall, {serial:.0f}s of job time")
    for label in failed:
        print(f"  failed: {label} (log: {out / label / 'job.log'})")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
