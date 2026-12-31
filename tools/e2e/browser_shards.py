#!/usr/bin/env python3
"""Run the browser E2E gate on several Macs at once.

    tools/e2e/browser_shards.py --hosts "$XLQY_SHARD_HOSTS" \\
      --tree <built web tree> --release <cargo target>/release --out artifacts/shards

The checkout, the web tree, the test server and the test binaries are copied
to every host, to the same absolute paths as here (the binaries hold the
checkout's path and the server's: tests built in another directory than
--release would start another server, so they are refused). The SHA-256 of
server, tests and web client is compared on every host before and after. Then each host runs one job at a time with its own fresh
headless Chrome; an idle host takes the longest job left. A job that fails
runs once more, on another host when there is one, and is reported as flaky
if it then passes.

Jobs come from tools/e2e/browser_jobs.txt, one per line:

    <seconds> <label> <test binary>[:<test filter>] [NAME=value ...]

The summary ends with the browser cases that exist but were not run: the jobs
of the other lists (browser_jobs_extended.txt), those left out by --only, and
the browser tests that stand in no list.

Host names are machine-local: pass --hosts or set XLQY_SHARD_HOSTS (comma or
space separated SSH destinations, key login). XLQY_SHARD_ALSO names further
local paths to copy, separated by ':' (the private inputs some suites need).
See docs/e2e-headless-chrome.md.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import re
import shlex
import subprocess
import sys
import threading
import time
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
JOBS = Path(__file__).with_name("browser_jobs.txt")
TESTS = REPO / "server/crates/server/tests"
HOST_SCRIPT = REPO / "tools/e2e/browser_shard_host.sh"
SSH = ("ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=8")
SSH_LOST = 255
# Never copied: build output, installed packages and the private art.
EXCLUDES = (
    ".git", "target", "target-*", "node_modules", "__pycache__", ".pwright", ".venv",
    "/assets", "/client/assets", "/artifacts",
)
LABEL = re.compile(r"^[A-Za-z0-9_.-]+$")
BINARY = re.compile(r"^[a-z0-9_]+$")
ENV_NAME = re.compile(r"^[A-Z][A-Z0-9_]*$")
IGNORED_TEST = re.compile(r'#\[ignore(?:\s*=\s*"([^"]*)")?\]\s*(?:#\[[^\]]*\]\s*)*(?:pub )?(?:async )?fn (\w+)')
NEEDS_BROWSER = re.compile(r"chrome|browser|pwright|cdp", re.IGNORECASE)


@dataclass(frozen=True)
class Job:
    seconds: int
    label: str
    binary: str
    filter: str = ""
    env: tuple[tuple[str, str], ...] = ()


def parse_jobs(text: str) -> list[Job]:
    jobs = []
    for number, line in enumerate(text.splitlines(), 1):
        words = line.split("#", 1)[0].split()
        if not words:
            continue
        try:
            seconds, label, target, *settings = words
            binary, _, test_filter = target.partition(":")
            env = tuple(tuple(setting.split("=", 1)) for setting in settings)
            valid = LABEL.match(label) and BINARY.match(binary) and all(len(e) == 2 and ENV_NAME.match(e[0]) for e in env)
            if not valid:
                raise ValueError
            jobs.append(Job(int(seconds), label, binary, test_filter, env))
        except ValueError:
            raise SystemExit(f"jobs line {number}: want `<seconds> <label> <binary>[:<filter>] [NAME=value ...]`: {line!r}") from None
    labels = [job.label for job in jobs]
    if len(set(labels)) != len(labels):
        raise SystemExit("jobs: labels must be unique")
    return jobs


def browser_tests(tests: Path = TESTS) -> list[tuple[str, str]]:
    """(test binary, test) of every ignored test that needs a browser."""
    found = []
    for source in sorted(tests.rglob("*.rs")):
        binary = source.relative_to(tests).parts[0].removesuffix(".rs")
        for reason, name in IGNORED_TEST.findall(source.read_text(encoding="utf-8")):
            if NEEDS_BROWSER.search(f"{reason} {name}"):
                found.append((binary, name))
    return found


def unlisted(tests: list[tuple[str, str]], jobs: list[Job]) -> list[str]:
    """The browser tests that no job runs."""
    return [
        f"{binary}:{name}" for binary, name in tests
        if not any(job.binary == binary and job.filter in name for job in jobs)
    ]


def not_run(jobs: list[Job]) -> list[str]:
    """Summary lines: the browser cases that exist but are not in `jobs`."""
    lists = sorted(JOBS.parent.glob("browser_jobs*.txt"))
    known = {job.label: job for path in lists for job in parse_jobs(path.read_text(encoding="utf-8"))}
    left = sorted(set(known) - {job.label for job in jobs})
    alone = unlisted(browser_tests(), [*known.values(), *jobs])
    lines = [f"{len(left) + len(alone)} browser cases exist but were not run"]
    if left:
        minutes = sum(known[label].seconds for label in left) / 60
        lines.append(f"  in a list ({minutes:.0f} min): {', '.join(left)}")
    if alone:
        lines.append(f"  in no list: {', '.join(alone)}")
    return lines


def newest_binary(deps: Path, name: str) -> Path:
    """The last built test binary of `name` (cargo keeps the old ones)."""
    found = [p for p in deps.glob(f"{name}-*") if re.fullmatch(re.escape(name) + r"-[0-9a-f]{16}", p.name)]
    if not found:
        raise SystemExit(f"no test binary {name} in {deps}; build the tests first")
    return max(found, key=lambda p: p.stat().st_mtime)


class Plan:
    """The shared queue: longest job first, a failed one again elsewhere."""

    def __init__(self, jobs: list[Job], hosts: list[str], retries: int) -> None:
        self.waiting = sorted(jobs, key=lambda job: -job.seconds)
        self.hosts = set(hosts)
        self.retries = retries
        self.failed_on: dict[str, list[str]] = {}
        self.running = 0
        self.changed = threading.Condition()

    def take(self, host: str) -> Job | None:
        """The next job for `host`; None once nothing can come any more."""
        with self.changed:
            while True:
                if host not in self.hosts:
                    return None
                for job in self.waiting:
                    tried = self.failed_on.get(job.label, [])
                    if host not in tried or not self.hosts - set(tried):
                        self.waiting.remove(job)
                        self.running += 1
                        return job
                if not self.waiting and not self.running:
                    return None
                self.changed.wait()

    def done(self, host: str, job: Job, passed: bool) -> bool:
        """Record a result; True when it is final."""
        with self.changed:
            self.running -= 1
            final = True
            if not passed:
                tried = self.failed_on.setdefault(job.label, [])
                tried.append(host)
                final = len(tried) > self.retries
                if not final:
                    self.waiting.insert(0, job)
            self.changed.notify_all()
            return final

    def lost(self, host: str, job: Job | None) -> None:
        """The host is gone: its job goes back without counting as a failure."""
        with self.changed:
            self.hosts.discard(host)
            if job is not None:
                self.running -= 1
                self.waiting.insert(0, job)
            self.changed.notify_all()


@dataclass
class Report:
    passed: dict[str, float] = field(default_factory=dict)
    flaky: list[str] = field(default_factory=list)
    failed: list[str] = field(default_factory=list)


def ssh(host: str, command: str, timeout: float | None = None) -> subprocess.CompletedProcess:
    return subprocess.run([*SSH, host, command], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=timeout)


def rsync(host: str, source: Path, *options: str) -> None:
    """Copy a file or directory to the same absolute path on `host`."""
    made = ssh(host, "mkdir -p " + shlex.quote(str(source.parent)))
    if made.returncode:
        raise RuntimeError(f"{host}: {made.stderr.strip()}")
    origin = f"{source}/" if source.is_dir() else str(source)
    subprocess.run(["rsync", "-a", *options, "-e", shlex.join(SSH), origin, f"{host}:{shlex.quote(str(source))}"], check=True)


def wrong_servers(binaries: list[Path], server: Path) -> list[str]:
    """Test binaries that would start another server than the one copied:
    cargo writes the absolute path of the server it built into them."""
    ending, path = f"/{server.parent.name}/{server.name}".encode(), str(server).encode()
    return [binary.name for binary in binaries if ending in (data := binary.read_bytes()) and path not in data]


def changed_files(host: str, files: dict[Path, str]) -> list[str]:
    """What `host` has under these paths, when it is not the file with this SHA-256."""
    said = ssh(host, "shasum -a 256 " + shlex.join(map(str, files)), timeout=300).stdout
    there = {line[66:]: line[:64] for line in said.splitlines()}
    return [f"{path} is {there.get(str(path), 'missing')[:12]}, expected {want[:12]}"
            for path, want in files.items() if there.get(str(path)) != want]


def host_command(env: dict[str, str], *args: str) -> str:
    settings = " ".join(f"{name}={shlex.quote(value)}" for name, value in env.items())
    return f"env {settings} {shlex.quote(str(HOST_SCRIPT))} {shlex.join(args)}"


def sha256(paths: list[Path]) -> str:
    digest = hashlib.sha256()
    for path in paths:
        digest.update(path.read_bytes())
    return digest.hexdigest()


def wasm_parts(tree: Path) -> list[Path]:
    return sorted(tree.glob("*_bg.part*.wasm"), key=lambda p: int(re.search(r"\.part(\d+)-", p.name)[1]))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--hosts", default=os.environ.get("XLQY_SHARD_HOSTS", ""), help="SSH destinations")
    parser.add_argument("--tree", type=Path, required=True, help="built web client (build_web_client.sh --out)")
    parser.add_argument("--release", type=Path, required=True, help="cargo release directory with server and deps/")
    parser.add_argument("--out", type=Path, required=True, help="logs and evidence, one directory per job")
    parser.add_argument("--jobs", type=Path, default=JOBS)
    parser.add_argument("--only", nargs="+", default=[], metavar="LABEL", help="run just these jobs")
    parser.add_argument("--retries", type=int, default=1, help="further runs of a failed job (default 1)")
    parser.add_argument("--timeout", type=int, default=1800, help="seconds per job (default 1800)")
    parser.add_argument("--no-sync", action="store_true", help="the hosts already have these files")
    options = parser.parse_args(argv)

    hosts = [h for h in re.split(r"[,\s]+", options.hosts) if h]
    if not hosts:
        parser.error("no hosts: pass --hosts or set XLQY_SHARD_HOSTS")
    jobs = parse_jobs(options.jobs.read_text(encoding="utf-8"))
    if options.only:
        unknown = set(options.only) - {job.label for job in jobs}
        if unknown:
            parser.error(f"unknown jobs: {', '.join(sorted(unknown))}")
        jobs = [job for job in jobs if job.label in options.only]
    tree, release, out = options.tree.resolve(), options.release.resolve(), options.out.resolve()
    binaries = {job.binary: newest_binary(release / "deps", job.binary) for job in jobs}
    server = release / "server"
    also = [Path(p) for p in os.environ.get("XLQY_SHARD_ALSO", "").split(":") if p]
    for path in (tree / "index.html", server, *also):
        if not path.exists():
            parser.error(f"{path} does not exist")
    if wrong := wrong_servers(list(binaries.values()), server):
        parser.error(f"these were built elsewhere and would not start {server}: {', '.join(wrong)}")
    out.mkdir(parents=True, exist_ok=True)
    tested = {path: sha256([path]) for path in (server, *binaries.values(), tree / "index.html", *wasm_parts(tree))}

    env = {
        "XLQY_SHARD_TREE": str(tree),
        "XLQY_SHARD_OUT": str(out),
        "XLQY_E2E_EXPECTED_SERVER_SHA256": sha256([server]),
        "XLQY_E2E_EXPECTED_WASM_SHA256": sha256(wasm_parts(tree)),
    }
    report_file = tree.with_name(tree.name + ".pack-report.json")
    if report_file.exists():
        env["XLQY_ASSET_PACK_REPORT"] = str(report_file)
    for name in ("XLQY_ORIGINAL_SOURCE", "XLQY_SHARD_CHROME", "XLQY_SHARD_CDP_PORT", "XLQY_SHARD_PAGE_PORT"):
        if os.environ.get(name):
            env[name] = os.environ[name]

    def prepare(host: str) -> None:
        if not options.no_sync:
            rsync(host, REPO, "--delete", *(f"--exclude={pattern}" for pattern in EXCLUDES))
            rsync(host, tree, "--delete")
            for path in (*([report_file] if report_file.exists() else []), server, *binaries.values(), *also):
                rsync(host, path)
        if changed := changed_files(host, tested):
            raise RuntimeError(f"{host}: {'; '.join(changed)}")
        checked = ssh(host, host_command(env, "check"), timeout=120)
        if checked.returncode:
            raise RuntimeError(f"{host}: {(checked.stderr or checked.stdout).strip()}")
        print(f"{host}: {checked.stdout.strip()}", flush=True)

    problems: dict[str, Exception] = {}

    def guarded_prepare(host: str) -> None:
        try:
            prepare(host)
        except (RuntimeError, OSError, subprocess.SubprocessError) as error:
            problems[host] = error

    started = time.monotonic()
    run_threads(guarded_prepare, hosts)
    for host, error in problems.items():
        print(f"{host}: left out: {error}", file=sys.stderr)
    hosts = [host for host in hosts if host not in problems]
    if not hosts:
        return 1
    print(f"{len(jobs)} jobs, {len(hosts)} hosts ready after {time.monotonic() - started:.0f}s", flush=True)

    plan, report, lock = Plan(jobs, hosts, options.retries), Report(), threading.Lock()

    def work(host: str) -> None:
        while (job := plan.take(host)) is not None:
            command = host_command({**env, **dict(job.env)}, "run", job.label, str(binaries[job.binary]), *([job.filter] if job.filter else []))
            began = time.monotonic()
            try:
                done = ssh(host, command, timeout=options.timeout)
                code, said = done.returncode, (done.stdout + done.stderr).strip()
            except subprocess.TimeoutExpired:
                code, said = 1, f"no result after {options.timeout}s"
                ssh(host, host_command(env, "stop"))
            if code == SSH_LOST:
                print(f"{host}: connection lost during {job.label}; the job goes to another host", flush=True)
                plan.lost(host, job)
                return
            elapsed = time.monotonic() - began
            attempt = len(plan.failed_on.get(job.label, [])) + 1
            # Evidence of every attempt: <out>/<label> or <out>/<label>.<attempt>.
            kept = out / (job.label if attempt == 1 else f"{job.label}.{attempt}")
            subprocess.run(
                ["rsync", "-a", "-e", shlex.join(SSH), f"{host}:{shlex.quote(str(out / job.label))}/", f"{kept}/"],
                capture_output=True, check=False,
            )
            final = plan.done(host, job, code == 0)
            with lock:
                verdict = "ok" if code == 0 else "FAILED" if final else "failed, runs again"
                print(f"{host}: {job.label} {verdict} in {elapsed:.0f}s {said.splitlines()[-1][:120] if said else ''}", flush=True)
                if code == 0:
                    report.passed[job.label] = elapsed
                    if attempt > 1:
                        report.flaky.append(job.label)
                elif final:
                    report.failed.append(job.label)

    began = time.monotonic()
    run_threads(work, hosts)
    wall = time.monotonic() - began
    tampered = [f"{host}: {line}" for host in hosts for line in changed_files(host, tested)]
    missing = sorted({job.label for job in jobs} - set(report.passed) - set(report.failed))
    print(f"\n{len(report.passed)} of {len(jobs)} jobs passed in {wall / 60:.1f} min "
          f"({sum(report.passed.values()) / 60:.0f} min of passed job time)")
    for title, labels in (("passed only on the second run", report.flaky), ("failed", report.failed), ("not run (no host left)", missing)):
        for label in sorted(labels):
            print(f"  {title}: {label} (log: {out / label / 'job.log'})")
    for line in tampered:
        print(f"  NOT VALID, a tested file changed during the run: {line}")
    print("\n".join(not_run(jobs)))
    return 1 if report.failed or missing or tampered else 0


def run_threads(function, items) -> None:
    threads = [threading.Thread(target=function, args=(item,)) for item in items]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


if __name__ == "__main__":
    sys.exit(main())
