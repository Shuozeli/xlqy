"""Measure on-demand asset traffic through the real browser client.

Phases (each measured from CDP Network events of the task-owned tab, with
the HTTP cache disabled and the origin's persistent asset store cleared
first, so every byte is a network byte):

1. startup   - page load until the login screen is idle;
2. login     - typed account/password until the character list;
3. enter     - 进入游戏 until 杭州城 renders (map ready, every actor sprite
               loaded, network quiet);
4. relog     - a second account parked beside the 天目山 portal logs in
               (page reload with startup credentials, memory caches gone);
5. map_change - walking into the portal until 天目山 renders and the
               network is quiet;
6. warm_reload - the same page reloaded again: what a returning player
               downloads (the persistent asset store may answer instead).

``--assert`` enforces the thresholds; without it the script only measures
(used for the "before" baseline).

Loading bars (asserted with ``--assert`` too): the page's startup bar
(client/web/loading.js) must show the WASM download with increasing bytes,
reach the client's stages and be gone once the first frame is drawn; the
in-game bar (screen_ui/asset_progress, ``asset_stream.progress`` in the
render report) must be visible while the map change downloads and hidden
once the network is quiet.

``--locale zh|en`` pins the UI language (default zh, so the result does not
depend on the browser's language). In an English session the declared
English variants of UI images (``assets/ui/i18n/en/``) must replace their
Chinese sources and load only for the screens actually shown; a Chinese
session must request no variant at all.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path
from urllib.parse import unquote, urlencode, urlparse

from gameplay_browser import GameBrowser
from gameplay_browser.asset_traffic import (
    Phase,
    in_flight,
    last_activity,
    load_pack_report,
    package_totals,
    read_events,
    summarize,
)

PASSWORD = "dev"
CITY_ACCOUNT = "ondemand-city"
CITY_CHARACTER = "按需城中"
PORTAL_ACCOUNT = "ondemand-portal"
PORTAL_CHARACTER = "按需出城"
CITY = "杭州城"
DESTINATION = "天目山"
# Centre of the 杭州城 -> 天目山 region quad.
PORTAL_AT = (385, 314)
QUIET_MS = 2500
QUIET_BUDGET_MS = 90_000
R = "JSON.parse(window.xlqy_render())"
RECORDER = Path(__file__).with_name("cdp-network-recorder.mjs")

# Thresholds for --assert (network bytes as Chrome reports them). Measured
# 2026-11-19 (docs/web-on-demand-assets.md): before / after this change.
# Login + entering 杭州城: 21.5 MiB (2.3%) / ~11.5 MiB (1.2%) of assets/.
MAX_ENTER_ASSET_SHARE = 0.02
# Portal walk to 天目山: 22.8 MiB, 248 requests / ~2.3 MiB, ~55 requests.
MAX_MAP_CHANGE_ASSET_BYTES = 6 * 1024 * 1024
MAX_MAP_CHANGE_REQUESTS = 200
# A returning player (reload): 32.4 MiB / under 2 MiB non-wasm.
MAX_WARM_ASSET_BYTES = 4 * 1024 * 1024
# The returning player now goes straight back into the game and starts the
# map's music next to the title theme (2ef4a6f5d remembered-login entry).
# Music is streamed by media elements with range requests and never goes
# through the persistent asset store, so it is budgeted on its own instead of
# inside MAX_WARM_ASSET_BYTES: at most the title theme plus the destination's
# track (title.mp3 2.7 MiB + 野外004.mp3 1.2 MiB measured 2026-11-23).
MAX_WARM_MUSIC_TRACKS = 2
MAX_WARM_MUSIC_BYTES = 8 * 1024 * 1024
# The English variants the scenario's screens draw: the login panel, the
# character list (panel + the taoist-female archetype badge) and the chat
# message box of the HUD. Any other variant (inventory, shop, help, ...)
# belongs to a window this scenario never opens.
EN_SHOWN_VARIANTS = {
    "ui/i18n/en/session/images/login-panel_f000.png",
    "ui/i18n/en/session/images/character-panel_f000.png",
    "ui/i18n/en/character-creation/images/archetype-taoist-female_f000.png",
    "ui/i18n/en/game-hud/chat-message-box-panel_f000.png",
}
EN_LOGIN_PANEL = "ui/i18n/en/session/images/login-panel_f000.png"


def now_ms() -> int:
    return int(time.time() * 1000)


def dump(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def page_url(options: argparse.Namespace, credentials: tuple[str, str] | None) -> str:
    query = {
        "locale": options.locale,
        "asset-base": options.asset_base.rstrip("/"),
        "debug-simulation": "1",
        "ws-url": options.ws_url,
        "server-http-base": options.backend_url.rstrip("/"),
    }
    if options.page_query:
        query.update(dict(pair.split("=", 1) for pair in options.page_query.split("&")))
    if credentials:
        query.update({"account": credentials[0], "password": PASSWORD, "char": credentials[1]})
    return options.base_url.rstrip("/") + "/?" + urlencode(query)


class Recorder:
    def __init__(self, browser: GameBrowser, out: Path, origin: str, *extra: str):
        state = json.loads((Path(browser.work_dir) / ".pwright/state.json").read_text())
        self.path = out / "network.jsonl"
        self.process = subprocess.Popen(
            [
                "node", str(RECORDER), "--cdp", browser.cdp,
                "--target", state["target_id"], "--out", str(self.path),
                "--disable-cache", "--clear-origin", origin, *extra,
            ],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        for _ in range(100):
            if self.path.exists() and '"ready":true' in self.path.read_text():
                return
            if self.process.poll() is not None:
                raise RuntimeError(f"recorder exited: {self.process.communicate()}")
            time.sleep(0.1)
        raise RuntimeError("recorder did not attach")

    def events(self) -> list[dict]:
        return read_events(self.path)

    def wait_quiet(self) -> int:
        """Block until no request is in flight and none started for QUIET_MS."""
        deadline = now_ms() + QUIET_BUDGET_MS
        while now_ms() < deadline:
            events = self.events()
            idle = now_ms() - last_activity(events)
            if in_flight(events) == 0 and idle >= QUIET_MS:
                return last_activity(events) + 1
            time.sleep(0.25)
        raise RuntimeError(f"network never went quiet ({in_flight(self.events())} in flight)")

    def stop(self) -> None:
        self.process.terminate()
        self.process.wait(timeout=10)


# Samples `asset_stream.progress.visible` every 100 ms inside the page (a
# pwright call per sample would miss a short batch).
BAR_SAMPLER_START = (
    "window.__xlqyBar=[];window.__xlqyBarTimer=setInterval(()=>{const p=" + R
    + ".asset_stream?.progress;window.__xlqyBar.push({t:Date.now(),v:p?.visible??null,"
    "batches:p?.batches??0});},100);true"
)
BAR_SAMPLER_STOP = "clearInterval(window.__xlqyBarTimer);window.__xlqyBar"


def startup_bar(browser: GameBrowser) -> dict:
    """What the page's startup bar showed, once the client removed it."""
    browser.wait("window.xlqyLoading?.state.done===true&&!document.getElementById('xlqy-loading')")
    return browser.ev(
        "(()=>({history:window.xlqyLoading.history,state:window.xlqyLoading.state,"
        "overlay:!!document.getElementById('xlqy-loading')}))()"
    )


def startup_bar_checks(bar: dict, packed: bool) -> dict:
    history = bar["history"]
    downloads = [entry for entry in history if entry["stage"] == "download"]
    received = [entry["received"] for entry in downloads]
    fractions = [entry["fraction"] for entry in history]
    stages = [entry["stage"] for entry in history]
    return {
        "startup_bar_samples": len(history),
        # Real bytes: several distinct, increasing received counts against
        # the page's total. Only the deployed (packed) page streams the WASM
        # parts itself; a plain trunk page lets wasm-bindgen fetch it.
        "startup_bar_bytes_increase_ok": not packed
        or (
            len(set(received)) >= 3
            and received == sorted(received)
            and downloads[-1]["total"] > 0
        ),
        "startup_bar_monotonic_ok": fractions == sorted(fractions),
        "startup_bar_stages_ok": {"download", "index", "start", "done"} <= set(stages)
        and stages[-1] == "done",
        "startup_bar_removed_ok": bar["state"]["done"] and not bar["overlay"],
    }


def map_change_bar_checks(samples: list[dict], after: dict) -> dict:
    shown = [sample["v"] for sample in samples if sample["v"]]
    return {
        "map_change_bar_samples": len(samples),
        "map_change_bar_shown": len(shown),
        "map_change_bar_peak_requests": max((view["requests"] for view in shown), default=0),
        "map_change_bar_visible_ok": any(view["requests"] > 0 for view in shown),
        # Hidden again once the stream is idle (quiet 2.5 s > linger).
        "map_change_bar_hidden_ok": after["visible"] is None and after["enabled"],
    }


def render_evidence(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=" + R + ";return {map:r.map,actor_sprites:r.actor_sprites,"
        "actor_count:r.actor_count,player:{sprite_drawn:r.player.sprite_drawn,"
        "confirmed:r.player.confirmed},asset_stream:r.asset_stream??null};})()"
    )


def wait_map(browser: GameBrowser, name: str) -> None:
    browser.wait(
        "(()=>{const s=JSON.parse(window.xlqy_session_state()),r=" + R + ";return s.screen==='Game'"
        "&&r.map.name===" + json.dumps(name, ensure_ascii=False) + "&&r.map.ready;})()"
    )
    browser.ready()


def shot_bar(browser: GameBrowser, path: Path) -> None:
    """Screenshot the in-game bar once it shows (evidence only, not asserted)."""
    for _ in range(60):
        if browser.ev(R + ".asset_stream?.progress?.visible!=null"):
            browser.pw("screenshot", "--filename", str(path))
            return
        time.sleep(0.05)


def type_text(browser: GameBrowser, identifier: str, value: str) -> None:
    browser.click(identifier)
    for character in value:
        browser.pw("press", character)


def run(options: argparse.Namespace, browser: GameBrowser, report: dict) -> None:
    out = options.out
    origin = "{0.scheme}://{0.netloc}".format(urlparse(options.base_url))
    # The shared Chrome profile may remember a login (8de01aa43), which would
    # skip the typed login of phase 2. Forget it on the game origin before
    # the recorder starts, so no reload lands inside a measured phase (the
    # recorder disables the HTTP cache and clears the asset store anyway).
    browser.pw("open", page_url(options, None))
    browser.wait("window.xlqy_ready===true")
    browser.forget_remembered_login()
    browser.pw("goto", "data:text/html,xlqy-asset-e2e")
    recorder = Recorder(browser, out, origin)
    phases: list[Phase] = []
    renders: dict[str, dict] = {}
    try:
        # 1. startup: page load to an idle login screen.
        started = now_ms()
        browser.pw("goto", page_url(options, None))
        browser.wait("window.xlqy_ready===true")
        browser.activate()
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Login'")
        report["startup_bar"] = startup_bar(browser)
        ended = recorder.wait_quiet()
        phases.append(Phase("startup", started, ended))

        # 2. login: typed credentials until the character list.
        started = now_ms()
        browser.click("session.login.clear")
        type_text(browser, "session.login.account", CITY_ACCOUNT)
        type_text(browser, "session.login.password", PASSWORD)
        browser.click("session.login.submit")
        browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
        ended = recorder.wait_quiet()
        phases.append(Phase("login", started, ended))

        # 3. enter 杭州城.
        started = now_ms()
        browser.click("session.character-select.enter")
        wait_map(browser, CITY)
        ended = recorder.wait_quiet()
        phases.append(Phase("enter_city", started, ended))
        renders["enter_city"] = render_evidence(browser)
        browser.pw("screenshot", "--filename", str(out / "01-city.png"))

        # 4. relog beside the portal (fresh page: memory caches are gone).
        started = now_ms()
        browser.pw("goto", page_url(options, (PORTAL_ACCOUNT, PORTAL_CHARACTER)))
        wait_map(browser, CITY)
        browser.activate()
        ended = recorder.wait_quiet()
        phases.append(Phase("relog_portal", started, ended))
        renders["relog_portal"] = render_evidence(browser)

        # 5. walk into the 天目山 region.
        started = now_ms()
        browser.ev(BAR_SAMPLER_START)
        browser.ev("window.xlqy_cmd(" + json.dumps(f"walk {PORTAL_AT[0]} {PORTAL_AT[1]}") + ");true")
        shot_bar(browser, out / "02a-loading-bar.png")
        wait_map(browser, DESTINATION)
        ended = recorder.wait_quiet()
        phases.append(Phase("map_change", started, ended))
        report["map_change_bar"] = {
            "samples": browser.ev(BAR_SAMPLER_STOP),
            "after": browser.ev(R + ".asset_stream.progress"),
        }
        renders["map_change"] = render_evidence(browser)
        browser.pw("screenshot", "--filename", str(out / "02-destination.png"))

        # 6. a returning player: reload the destination page.
        started = now_ms()
        browser.pw("goto", page_url(options, (PORTAL_ACCOUNT, PORTAL_CHARACTER)))
        wait_map(browser, DESTINATION)
        browser.activate()
        ended = recorder.wait_quiet()
        phases.append(Phase("warm_reload", started, ended))
        renders["warm_reload"] = render_evidence(browser)
    finally:
        recorder.stop()
    events = recorder.events()
    # A packed origin (content index v2): attribute packs to directories
    # with the export's test-only report (XLQY_ASSET_PACK_REPORT).
    packs = load_pack_report(os.environ.get("XLQY_ASSET_PACK_REPORT"))
    report["packed_origin"] = bool(packs)
    report["phases"] = {phase.name: summarize(events, phase, packs) for phase in phases}
    report["renders"] = renders
    warm = next(phase for phase in phases if phase.name == "warm_reload")
    report["warm_audio_tracks"] = sorted(
        {
            unquote(urlparse(event["url"]).path).split("/assets/", 1)[1]
            for event in events
            if event["kind"] == "done"
            and warm.start_ms <= event["start"] < warm.end_ms
            and "/assets/audio/" in unquote(urlparse(event["url"]).path)
        }
    )
    report["ui_images"] = image_requests(events, phases, options.assets_dir)


def pack_members(path: str | None) -> dict[str, list[str]]:
    """``packs/<hash>.xpk`` -> member files, from the packed export's
    test-only report (empty for an unpacked origin)."""
    if not path:
        return {}
    report = json.loads(Path(path).read_text(encoding="utf-8"))
    return {name: info["members"] for name, info in report["packs"].items()}


def image_requests(events: list[dict], phases: list[Phase], assets_dir: Path) -> dict:
    """Per phase: declared English variants and their Chinese sources requested.

    On an unpacked origin every image is its own URL. On a packed origin a
    pack brings its whole directory group, so variants fetched through a
    pack are listed with the pack's directory (``variant_pack_dirs``) and a
    Chinese source sharing a pack with other drawn images is only reported.
    """
    declaration = assets_dir.parent / "data/i18n/images/en.json"
    if not declaration.is_file():
        declaration = Path(__file__).resolve().parents[2] / "data/i18n/images/en.json"
    images = json.loads(declaration.read_text(encoding="utf-8"))["images"]
    sources = {image["source"] for image in images}
    variants = {image["variant"] for image in images}
    members = pack_members(os.environ.get("XLQY_ASSET_PACK_REPORT"))
    sizes = {
        variant: (assets_dir / variant).stat().st_size
        for variant in variants
        if (assets_dir / variant).is_file()
    }
    result: dict[str, dict] = {}
    for phase in phases:
        direct: list[str] = []
        packed: list[str] = []
        for event in events:
            if not (
                event["kind"] == "start"
                and phase.start_ms <= event["t"] < phase.end_ms
                and "/assets/" in event.get("url", "")
            ):
                continue
            path = unquote(urlparse(event["url"]).path).split("/assets/", 1)[1]
            if path in members:
                packed += members[path]
            else:
                direct.append(path)
        shown = sorted({path for path in direct + packed if path in variants})
        result[phase.name] = {
            "variants": shown,
            "variant_bytes": sum(sizes.get(path, 0) for path in shown),
            "variant_pack_dirs": sorted(
                {path.rsplit("/", 1)[0] for path in packed if path in variants}
            ),
            "sources": sorted({path for path in direct if path in sources}),
            "sources_via_pack": sorted({path for path in packed if path in sources}),
        }
    return result


def assess(report: dict) -> dict:
    total = report["package"]["bytes"]
    phases = report["phases"]
    renders = report["renders"]
    enter_bytes = phases["login"]["asset_bytes"] + phases["enter_city"]["asset_bytes"]
    change = phases["map_change"]
    warm = phases["warm_reload"]
    warm_audio = warm["families"].get("audio", {"requests": 0, "bytes": 0})
    warm_store_bytes = warm["asset_bytes"] - warm_audio["bytes"]
    warm_music = {
        "bytes": warm_audio["bytes"],
        "requests": warm_audio["requests"],
        "tracks": report["warm_audio_tracks"],
        "music_tracks": [
            track for track in report["warm_audio_tracks"] if track.startswith("audio/music/")
        ],
    }
    foreign_tiles = [name for name in change["tile_maps"] if name != DESTINATION]
    checks = {
        "enter_share": round(enter_bytes / total, 4),
        "enter_share_ok": enter_bytes <= MAX_ENTER_ASSET_SHARE * total,
        "map_change_bytes_ok": change["asset_bytes"] <= MAX_MAP_CHANGE_ASSET_BYTES,
        "map_change_requests_ok": change["requests"] <= MAX_MAP_CHANGE_REQUESTS,
        "map_change_only_destination_tiles_ok": not foreign_tiles,
        # The destination's typed frame and minimap were warmed beside the
        # portal, so the walk itself requests no map file.
        "portal_destination_prefetched_ok": change["families"].get("map", {}).get("requests", 0) == 0,
        "warm_asset_bytes": warm_store_bytes,
        "warm_asset_bytes_ok": warm_store_bytes <= MAX_WARM_ASSET_BYTES,
        "warm_music": warm_music,
        "warm_music_ok": (
            set(warm_music["tracks"]) <= set(warm_music["music_tracks"])
            and len(warm_music["tracks"]) <= MAX_WARM_MUSIC_TRACKS
            and warm_music["bytes"] <= MAX_WARM_MUSIC_BYTES
        ),
        "warm_store_hits_ok": (renders["warm_reload"].get("asset_stream") or {}).get("store_hits", 0) > 0,
        "no_duplicate_downloads_ok": all(p["duplicate_asset_requests"] == 0 for p in phases.values()),
        "no_json_requests_ok": not any(p["json_requests"] for p in phases.values()),
        "no_failed_requests_ok": not any(p["failed"] or p["not_ok"] for p in phases.values()),
        "scenes_rendered_ok": all(
            r["map"]["ready"] and r["player"]["sprite_drawn"] and r["actor_sprites"]["failed"] == 0
            for r in renders.values()
        ),
    }
    checks.update(locale_checks(report))
    checks.update(startup_bar_checks(report["startup_bar"], report["packed_origin"]))
    bar = report["map_change_bar"]
    checks.update(map_change_bar_checks(bar["samples"], bar["after"]))
    checks["passed"] = all(value for key, value in checks.items() if key.endswith("_ok"))
    return checks


def locale_checks(report: dict) -> dict:
    images = report["ui_images"]
    variants = {path for phase in images.values() for path in phase["variants"]}
    sources = {path for phase in images.values() for path in phase["sources"]}
    pack_dirs = {path for phase in images.values() for path in phase["variant_pack_dirs"]}
    if report["locale"] == "zh":
        return {
            "locale_zh_requests_no_variant_ok": not variants,
            "locale_zh_sources": sorted(sources),
        }
    shown_dirs = {path.rsplit("/", 1)[0] for path in EN_SHOWN_VARIANTS}
    direct = {
        path
        for phase in images.values()
        for path in phase["variants"]
        if path.rsplit("/", 1)[0] not in phase["variant_pack_dirs"]
    }
    return {
        "locale_en_variants": sorted(variants),
        # A declared source is answered by its variant, never downloaded too
        # (an unpacked request; a pack may carry it beside drawn images).
        "locale_en_no_chinese_source_ok": not sources,
        # The login screen is drawn before any login frame: it must already
        # be English (and requested while the login screen is up).
        "locale_en_login_panel_at_startup_ok": EN_LOGIN_PANEL in images["startup"]["variants"],
        # Unpacked: only the drawn variants. Packed: only the packs of the
        # directories those variants live in.
        "locale_en_only_shown_variants_ok": direct <= EN_SHOWN_VARIANTS and pack_dirs <= shown_dirs,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--ws-url", required=True)
    parser.add_argument("--asset-base", required=True)
    parser.add_argument("--assets-dir", type=Path, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    # XLQY_ASSET_E2E_PAGE_QUERY (e.g. locale=en) reaches the script through
    # the cargo test harness, which passes no page query of its own.
    parser.add_argument("--page-query", default=os.environ.get("XLQY_ASSET_E2E_PAGE_QUERY", ""))
    # Pins the UI language (`?locale=`); the harness passes XLQY_ASSET_E2E_LOCALE.
    parser.add_argument("--locale", choices=["zh", "en"], default="zh")
    parser.add_argument("--assert", dest="enforce", action="store_true")
    options = parser.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    options.work_dir.mkdir(parents=True, exist_ok=True)
    browser = GameBrowser(str(options.work_dir))
    report: dict = {
        "scenario": "on-demand-assets-pwright",
        "status": "running",
        "base_url": options.base_url,
        "asset_base": options.asset_base,
        "locale": options.locale,
        "package": package_totals(options.assets_dir),
    }
    try:
        run(options, browser, report)
        report["checks"] = assess(report)
        report["status"] = "passed" if report["checks"]["passed"] or not options.enforce else "failed"
    except Exception as error:  # noqa: BLE001 - recorded, then re-raised
        report.update(status="failed", error=repr(error))
        try:  # what the page shows when a wait timed out
            report["failure_render"] = browser.ev(
                "(()=>{const r=" + R + ";return {map:r.map,actor_sprites:r.actor_sprites,"
                "actor_count:r.actor_count,asset_stream:r.asset_stream??null};})()"
            )
        except RuntimeError as probe:
            report["failure_render"] = repr(probe)
        raise
    finally:
        dump(options.out / "report.json", report)
        try:
            browser.pw("close")
        except RuntimeError:
            pass
    if report["status"] != "passed":
        sys.exit(f"thresholds failed: {json.dumps(report['checks'], ensure_ascii=False)}")


if __name__ == "__main__":
    main()
