"""Bound the dedicated-Chrome cost of the local-player prefetch plan."""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import time
from pathlib import Path
from urllib.parse import parse_qs, urlsplit
from gameplay_browser.driver import E2E_CHROME, DEFAULT_CDP_ENDPOINT  # noqa: E402

PROFILE_MARKER = os.environ.get("XLQY_CHROME_PROFILE_MARKER", "Chrome CDP")
MIB = 1024


def command(args: list[str], cwd: Path, *, check: bool = True) -> str:
    result = subprocess.run(args, cwd=cwd, text=True, capture_output=True, check=False)
    if check and result.returncode:
        raise RuntimeError(
            f"command failed ({result.returncode}): {' '.join(args)}\n"
            f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )
    return result.stdout.strip()


def chrome_processes() -> dict[int, dict[str, int | str]]:
    rows: dict[int, dict[str, int | str]] = {}
    output = subprocess.run(
        ["ps", "-axo", "pid=,ppid=,rss=,command="],
        text=True,
        capture_output=True,
        check=True,
    ).stdout
    for line in output.splitlines():
        fields = line.strip().split(None, 3)
        if len(fields) != 4 or PROFILE_MARKER not in fields[3]:
            continue
        pid, ppid, rss, process = fields
        role = "other"
        if "Helper (Renderer)" in process and "--type=renderer" in process:
            role = "renderer"
        elif "--type=gpu-process" in process:
            role = "gpu"
        rows[int(pid)] = {
            "pid": int(pid),
            "ppid": int(ppid),
            "rss_kib": int(rss),
            "role": role,
        }
    return rows


def evaluate(work: Path, expression: str):
    output = command(
        ["pwright", "--cdp", DEFAULT_CDP_ENDPOINT, "eval", expression], work
    )
    return json.loads(output)


def sample(work: Path, baseline: dict[int, dict[str, int | str]], elapsed: float) -> dict:
    processes = chrome_processes()
    new_rows = [row for pid, row in processes.items() if pid not in baseline]
    role_delta = {
        role: (
            sum(row["rss_kib"] for row in processes.values() if row["role"] == role)
            - sum(row["rss_kib"] for row in baseline.values() if row["role"] == role)
        )
        / MIB
        for role in ("renderer", "gpu")
    }
    state = evaluate(
        work,
        "JSON.stringify((()=>{const r=JSON.parse(window.xlqy_render());return{"
        "screen:JSON.parse(window.xlqy_session_state()).screen,"
        "map_ready:r.map.ready&&r.map.background.ready,"
        "player_sprite:r.player.sprite_drawn,"
        "player_action:r.player.action,actor_count:r.actor_count,"
        "actor_loaded:r.actor_sprites.loaded,actor_failures:r.actor_sprites.failed,"
        "resources:performance.getEntriesByType('resource').length,"
        "js_heap:performance.memory?.usedJSHeapSize??null};})())",
    )
    state = json.loads(state)
    new_renderers = [row for row in new_rows if row["role"] == "renderer"]
    return {
        "elapsed_seconds": round(elapsed, 3),
        "new_renderer_rss_mib": round(
            sum(row["rss_kib"] for row in new_renderers) / MIB,
            3,
        ),
        "largest_new_renderer_rss_mib": round(
            max((row["rss_kib"] for row in new_renderers), default=0) / MIB, 3
        ),
        "new_gpu_rss_mib": round(
            sum(row["rss_kib"] for row in new_rows if row["role"] == "gpu") / MIB, 3
        ),
        "renderer_rss_delta_mib": round(role_delta["renderer"], 3),
        "gpu_rss_delta_mib": round(role_delta["gpu"], 3),
        "new_processes": new_rows,
        "state": state,
    }


def run(args: argparse.Namespace) -> bool:
    parsed = urlsplit(args.url)
    query = parse_qs(parsed.query, strict_parsing=True)
    if (
        parsed.hostname != "dev.example.com"
        or query.get("debug-simulation") != ["1"]
        or query.get("server-port") is None
    ):
        raise ValueError("expected an explicit Tailscale debug-runtime URL")
    args.out.mkdir(parents=True, exist_ok=False)
    work = args.out / "pwright"
    work.mkdir()
    command([E2E_CHROME, "start"], work)
    command([E2E_CHROME, "status"], work)
    baseline = chrome_processes()
    opened = False
    report = {
        "passed": False,
        "scope": "dedicated Chrome local-player prefetch RSS bound",
        "url": args.url,
        "duration_seconds": args.duration_seconds,
        "sample_seconds": args.sample_seconds,
        "baseline_processes": list(baseline.values()),
        "samples": [],
    }
    started = time.monotonic()
    try:
        command(
            ["pwright", "--cdp", DEFAULT_CDP_ENDPOINT, "open", args.url], work
        )
        opened = True
        command(
            [
                "pwright",
                "--cdp",
                DEFAULT_CDP_ENDPOINT,
                "wait-until",
                "(()=>{const s=JSON.parse(window.xlqy_session_state());const r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true&&s.screen==='Game'&&r.map.ready&&r.map.background.ready&&r.player.sprite_drawn&&r.actor_sprites.failed===0&&r.actor_sprites.loaded===r.actor_count;})()",
                "--timeout",
                "120000",
            ],
            work,
        )
        command(["pwright", "--cdp", DEFAULT_CDP_ENDPOINT, "press", "z"], work)
        command(
            [
                "pwright",
                "--cdp",
                DEFAULT_CDP_ENDPOINT,
                "wait-until",
                "JSON.parse(window.xlqy_render()).player.action==='打坐'",
                "--timeout",
                "10000",
            ],
            work,
        )
        while True:
            elapsed = time.monotonic() - started
            report["samples"].append(sample(work, baseline, elapsed))
            if elapsed >= args.duration_seconds:
                break
            time.sleep(min(args.sample_seconds, args.duration_seconds - elapsed))
        command(
            [
                "pwright",
                "--cdp",
                DEFAULT_CDP_ENDPOINT,
                "screenshot",
                "--filename",
                str(args.out / "final.png"),
            ],
            work,
        )
        samples = report["samples"]
        warm = [row for row in samples if row["elapsed_seconds"] >= args.warmup_seconds]
        game_renderers = [row["largest_new_renderer_rss_mib"] for row in warm]
        aggregate_renderers = [row["new_renderer_rss_mib"] for row in warm]
        gates = [row["state"] for row in samples]
        report.update(
            peak_game_renderer_rss_mib=max(game_renderers),
            warm_game_renderer_growth_mib=max(game_renderers) - min(game_renderers),
            peak_aggregate_new_renderer_rss_mib=max(aggregate_renderers),
            render_gate_passed=all(
                row["screen"] == "Game"
                and row["map_ready"]
                and row["player_sprite"]
                and row["actor_failures"] == 0
                and row["actor_loaded"] == row["actor_count"]
                for row in gates
            ),
        )
        report["passed"] = (
            report["render_gate_passed"]
            and report["peak_game_renderer_rss_mib"] <= args.max_renderer_mib
            and report["warm_game_renderer_growth_mib"] <= args.max_warm_growth_mib
        )
    except Exception as error:  # noqa: BLE001 - preserve exact E2E failure
        report["error"] = repr(error)
    finally:
        if opened:
            command(
                ["pwright", "--cdp", DEFAULT_CDP_ENDPOINT, "close"],
                work,
                check=False,
            )
            time.sleep(2)
        report["after_close_processes"] = list(chrome_processes().values())
        (args.out / "summary.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
    print(json.dumps(report, ensure_ascii=False))
    return bool(report["passed"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--duration-seconds", type=float, default=180)
    parser.add_argument("--sample-seconds", type=float, default=15)
    parser.add_argument("--warmup-seconds", type=float, default=60)
    parser.add_argument("--max-renderer-mib", type=float, default=1536)
    parser.add_argument("--max-warm-growth-mib", type=float, default=256)
    raise SystemExit(0 if run(parser.parse_args()) else 1)
