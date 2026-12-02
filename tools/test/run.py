#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
"""Run the repository's test suites from tools/test/suites.toml.

    uv run tools/test/run.py list [--tier T] [--category C]
    uv run tools/test/run.py run  [ID ...] [--tier T] [--category C] [--ci-job J] [--strict] [--dry-run]
    uv run tools/test/run.py check

`run` executes each selected suite's steps in its directory and prints one
line per suite and a summary. A suite whose needs are missing is skipped
with the reason, or fails with --strict (CI). The `redis` need never uses
the developer's own Redis: it takes XLQY_REDIS_URL or starts a throwaway
redis-server for the run. `check` validates the manifest and that every
`pr` suite is run by its CI job.
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.request
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
MANIFEST = REPO / "tools/test/suites.toml"
CI_WORKFLOW = REPO / ".github/workflows/ci.yml"
TIER_ORDER = ("pr", "nightly", "release")
TOOL_NEEDS = {"cargo": "cargo", "node": "node", "pnpm": "pnpm", "uv": "uv", "wasm-bindgen": "wasm-bindgen"}
OTHER_NEEDS = {"redis", "chrome-cdp", "assets", "client-fonts", "original-sources", "windows-host", "phone"}
FIELDS = {"id", "tier", "category", "title", "cwd", "run", "env", "needs", "minutes", "ci_job", "how"}


@dataclass(frozen=True)
class Suite:
    id: str
    tier: str
    category: str
    title: str
    needs: tuple[str, ...]
    minutes: int
    cwd: str = "."
    run: tuple[tuple[str, ...], ...] = ()
    env: dict[str, str] = field(default_factory=dict)
    ci_job: str = ""
    how: str = ""


@dataclass(frozen=True)
class Manifest:
    tiers: dict[str, str]
    categories: dict[str, str]
    suites: tuple[Suite, ...]


def load(path: Path = MANIFEST) -> Manifest:
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    if data.get("version") != 1:
        raise SystemExit(f"{path}: unsupported manifest version {data.get('version')!r}")
    suites = []
    for raw in data.get("suite", []):
        unknown = set(raw) - FIELDS
        if unknown:
            raise SystemExit(f"{path}: suite {raw.get('id')!r} has unknown fields {sorted(unknown)}")
        suites.append(
            Suite(
                id=raw["id"],
                tier=raw["tier"],
                category=raw["category"],
                title=raw["title"],
                needs=tuple(raw.get("needs", ())),
                minutes=int(raw["minutes"]),
                cwd=raw.get("cwd", "."),
                run=tuple(tuple(step) for step in raw.get("run", ())),
                env=dict(raw.get("env", {})),
                ci_job=raw.get("ci_job", ""),
                how=raw.get("how", ""),
            )
        )
    return Manifest(dict(data["tiers"]), dict(data["categories"]), tuple(suites))


def ci_jobs(text: str) -> dict[str, str]:
    """Top-level job ids of a GitHub workflow mapped to their YAML blocks."""
    jobs, current, lines = {}, None, []
    in_jobs = False
    for line in text.splitlines():
        if line.startswith("jobs:"):
            in_jobs = True
            continue
        if in_jobs and re.match(r"^\S", line):
            break
        match = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line) if in_jobs else None
        if match:
            if current:
                jobs[current] = "\n".join(lines)
            current, lines = match.group(1), []
        elif current:
            lines.append(line)
    if current:
        jobs[current] = "\n".join(lines)
    return jobs


def problems(manifest: Manifest, workflow: str) -> list[str]:
    """Everything wrong with the manifest, and `pr` suites CI does not run."""
    out = []
    seen = set()
    jobs = ci_jobs(workflow)
    for suite in manifest.suites:
        where = f"suite {suite.id}"
        if suite.id in seen:
            out.append(f"{where}: duplicate id")
        seen.add(suite.id)
        if suite.tier not in manifest.tiers:
            out.append(f"{where}: unknown tier {suite.tier!r}")
        if suite.category not in manifest.categories:
            out.append(f"{where}: unknown category {suite.category!r}")
        for need in suite.needs:
            if need not in TOOL_NEEDS and need not in OTHER_NEEDS:
                out.append(f"{where}: unknown need {need!r}")
        if not (REPO / suite.cwd).is_dir():
            out.append(f"{where}: cwd {suite.cwd!r} does not exist")
        if not suite.run and not suite.how:
            out.append(f"{where}: needs `run` or `how`")
        if suite.tier == "pr":
            if not suite.run:
                out.append(f"{where}: a pr suite must have `run`")
            if not suite.ci_job:
                out.append(f"{where}: a pr suite must name its ci_job")
            elif suite.ci_job not in jobs:
                out.append(f"{where}: ci_job {suite.ci_job!r} is not a job in ci.yml")
            elif not re.search(rf"run\.py run --ci-job {re.escape(suite.ci_job)}\b", jobs[suite.ci_job]):
                out.append(f"{where}: ci.yml job {suite.ci_job!r} does not call `run.py run --ci-job {suite.ci_job}`")
        elif suite.ci_job:
            out.append(f"{where}: only pr suites run in CI (ci_job set on a {suite.tier} suite)")
    for job, block in jobs.items():
        for named in re.findall(r"run\.py run --ci-job ([A-Za-z0-9_-]+)", block):
            if named != job:
                out.append(f"ci.yml job {job!r} runs the suites of {named!r}")
            elif not any(s.ci_job == job for s in manifest.suites):
                out.append(f"ci.yml job {job!r} has no suites in the manifest")
    return out


def select(manifest: Manifest, ids=(), tier=None, category=None, ci_job=None) -> list[Suite]:
    """Suites by id, else by tier (cumulative), category and CI job."""
    by_id = {s.id: s for s in manifest.suites}
    if ids:
        missing = [i for i in ids if i not in by_id]
        if missing:
            raise SystemExit(f"unknown suites: {', '.join(missing)}")
        return [by_id[i] for i in ids]
    chosen = list(manifest.suites)
    if tier:
        if tier == "manual":
            chosen = [s for s in chosen if s.tier == "manual"]
        else:
            allowed = TIER_ORDER[: TIER_ORDER.index(tier) + 1]
            chosen = [s for s in chosen if s.tier in allowed]
    elif not ci_job and not category:
        chosen = [s for s in chosen if s.tier == "pr"]
    if category:
        chosen = [s for s in chosen if s.category == category]
    if ci_job:
        chosen = [s for s in chosen if s.ci_job == ci_job]
    return chosen


def missing_need(need: str, env: dict[str, str]) -> str | None:
    """Why `need` is not met here, or None."""
    if need == "wasm-bindgen":
        # The same places web-companion/scripts/build-wasm.mjs looks (it checks the version).
        caches = [Path.home() / "Library/Caches/dev.trunkrs.trunk", Path.home() / ".cache/trunk"]
        cached = any(any(c.glob("wasm-bindgen-*/wasm-bindgen")) for c in caches if c.is_dir())
        return None if env.get("WASM_BINDGEN") or shutil.which("wasm-bindgen") or cached else "wasm-bindgen is not installed"
    if need in TOOL_NEEDS:
        return None if shutil.which(TOOL_NEEDS[need]) else f"{need} is not on PATH"
    if need == "redis":
        return None if env.get("XLQY_REDIS_URL") or shutil.which("redis-server") else "no XLQY_REDIS_URL and no redis-server"
    if need == "chrome-cdp":
        # The browser suites default to the headless E2E Chrome
        # (tools/e2e/headless-chrome.sh); XLQY_CDP_URL names another one.
        url = env.get("XLQY_CDP_URL") or "http://127.0.0.1:9223"
        try:
            with urllib.request.urlopen(url.rstrip("/") + "/json/version", timeout=3):
                return None
        except OSError as error:
            return f"no CDP browser at {url}: {error}"
    if need == "assets":
        explicit = env.get("XLQY_TEST_ASSETS")
        if explicit:
            return None if Path(explicit).is_absolute() and Path(explicit, "maps").is_dir() else "XLQY_TEST_ASSETS has no maps/"
        return None if (REPO / "assets/maps").is_dir() else "the private assets/ are not checked out"
    if need == "client-fonts":
        fonts = REPO / "client/assets/fonts"
        absent = [f for f in ("cjk.ttf", "cjk-symbols.otf") if not (fonts / f).is_file()]
        return f"the private client fonts are not checked out: {', '.join(absent)}" if absent else None
    if need == "original-sources":
        absent = [p for p in ("Usr", "xlqy3") if not (REPO.parent / p).is_dir()]
        return f"original sources not beside the checkout: {', '.join(absent)}" if absent else None
    return f"{need} is set up by a person"


@contextmanager
def throwaway_redis():
    """A redis-server on a free loopback port with no persistence, stopped afterwards."""
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    with tempfile.TemporaryDirectory(prefix="xlqy-test-redis-") as work:
        process = subprocess.Popen(
            ["redis-server", "--port", str(port), "--bind", "127.0.0.1", "--save", "", "--appendonly", "no", "--dir", work],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        try:
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                try:
                    socket.create_connection(("127.0.0.1", port), timeout=0.2).close()
                    break
                except OSError:
                    time.sleep(0.1)
            else:
                raise SystemExit("throwaway redis-server did not start")
            yield f"redis://127.0.0.1:{port}/0"
        finally:
            process.terminate()
            process.wait(timeout=10)


def run_suites(suites: list[Suite], strict: bool, dry_run: bool) -> int:
    results = []
    with ExitStack() as stack:
        base = dict(os.environ)
        if any("redis" in s.needs and s.run for s in suites) and not base.get("XLQY_REDIS_URL") and shutil.which("redis-server") and not dry_run:
            base["XLQY_REDIS_URL"] = stack.enter_context(throwaway_redis())
        if any("assets" in s.needs for s in suites) and not base.get("XLQY_TEST_ASSETS") and (REPO / "assets/maps").is_dir():
            base["XLQY_TEST_ASSETS"] = str((REPO / "assets").resolve())
        for suite in suites:
            env = {**base, **suite.env}
            if not suite.run:
                results.append((suite, "SKIP", 0.0, f"not automated: {suite.how}"))
                print(f"SKIP {suite.id}: not automated ({suite.how})", flush=True)
                continue
            missing = [why for need in suite.needs if (why := missing_need(need, env))]
            if missing:
                verdict = "FAIL" if strict else "SKIP"
                results.append((suite, verdict, 0.0, "; ".join(missing)))
                print(f"{verdict} {suite.id}: {'; '.join(missing)}", flush=True)
                continue
            print(f"==> {suite.id} ({suite.cwd}): {suite.title}", flush=True)
            start = time.monotonic()
            verdict, detail = "PASS", ""
            for step in suite.run:
                print("    $ " + " ".join(step), flush=True)
                if dry_run:
                    continue
                code = subprocess.call(list(step), cwd=REPO / suite.cwd, env=env)
                if code != 0:
                    verdict, detail = "FAIL", f"`{' '.join(step)}` exited {code}"
                    break
            elapsed = time.monotonic() - start
            results.append((suite, "DRY" if dry_run else verdict, elapsed, detail))
            print(f"{'DRY ' if dry_run else verdict} {suite.id} {elapsed:.1f}s {detail}".rstrip(), flush=True)
    summary(results)
    return 1 if any(r[1] == "FAIL" for r in results) else 0


def summary(results) -> None:
    print("\n" + "-" * 72)
    for suite, verdict, elapsed, detail in results:
        print(f"{verdict:4} {suite.id:26} {elapsed:7.1f}s  {detail}")
    counts = {v: sum(1 for r in results if r[1] == v) for v in ("PASS", "FAIL", "SKIP", "DRY")}
    print(", ".join(f"{n} {v.lower()}" for v, n in counts.items() if n))
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if step_summary:
        with open(step_summary, "a", encoding="utf-8") as out:
            out.write("| Suite | Result | Time | Detail |\n| --- | --- | --- | --- |\n")
            for suite, verdict, elapsed, detail in results:
                out.write(f"| {suite.id} | {verdict} | {elapsed:.0f} s | {detail} |\n")


def list_suites(manifest: Manifest, suites: list[Suite]) -> None:
    env = dict(os.environ)
    for tier in (*TIER_ORDER, "manual"):
        group = [s for s in suites if s.tier == tier]
        if not group:
            continue
        print(f"\n{tier}: {manifest.tiers[tier]}")
        for s in group:
            missing = [n for n in s.needs if missing_need(n, env) and not (n == "redis" and not s.run)]
            state = "manual" if not s.run else ("ready" if not missing else "needs " + ",".join(missing))
            print(f"  {s.id:26} {s.category:12} ~{s.minutes:>3} min  {state:24} {s.title}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    for name in ("list", "run"):
        p = sub.add_parser(name)
        p.add_argument("--tier", choices=(*TIER_ORDER, "manual"))
        p.add_argument("--category")
        if name == "run":
            p.add_argument("ids", nargs="*")
            p.add_argument("--ci-job")
            p.add_argument("--strict", action="store_true", help="missing needs fail instead of skip (CI)")
            p.add_argument("--dry-run", action="store_true")
    sub.add_parser("check")
    args = parser.parse_args(argv)
    manifest = load()
    if args.command == "check":
        found = problems(manifest, CI_WORKFLOW.read_text(encoding="utf-8"))
        for problem in found:
            print(problem)
        print(f"{len(manifest.suites)} suites, {len(found)} problems")
        return 1 if found else 0
    if args.command == "list":
        list_suites(manifest, select(manifest, tier=args.tier or "release", category=args.category) + (
            [s for s in manifest.suites if s.tier == "manual"] if not args.tier else []))
        return 0
    suites = select(manifest, args.ids, args.tier, args.category, args.ci_job)
    if not suites:
        raise SystemExit("no suites selected")
    return run_suites(suites, args.strict, args.dry_run)


if __name__ == "__main__":
    sys.exit(main())
