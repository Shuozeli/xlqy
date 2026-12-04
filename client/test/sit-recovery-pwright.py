"""Press the real 打坐 hotkey (Z) in the browser and prove the HUD life rises.

Every outbound C2s frame is recorded by its FlatBuffers union type, so a
failure shows whether the client stood the character up again after Sit.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import time
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

# AnyC2s union discriminants (schema/protocol/wrapper.fbs order, NONE = 0).
C2S_STAND = 31
C2S_SIT = 47

# Record every outbound frame's AnyC2s type and the time it was sent. A
# frame inside the engine envelope (identifier "ENG1", sent when the server
# agreed to the subprotocol) is unwrapped to its GameMessage payload first;
# other engine messages (pings) are not game frames and are skipped.
CAPTURE_JS = """(()=>{if(window.__sitFrames)return true;window.__sitFrames=[];
const send=WebSocket.prototype.send;
const game=(bytes)=>{const v=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
if(bytes.byteLength<12||String.fromCharCode(bytes[8],bytes[9],bytes[10],bytes[11])!=='ENG1')return bytes;
const t=4+v.getUint32(4,true),vt=t-v.getInt32(t,true),kind=v.getUint16(vt+4,true);
if(!kind||v.getUint8(t+kind)!==1)return null;
const mo=t+v.getUint16(vt+6,true),m=mo+v.getUint32(mo,true),mvt=m-v.getInt32(m,true);
const po=m+v.getUint16(mvt+4,true),p=po+v.getUint32(po,true);
return bytes.subarray(p+4,p+4+v.getUint32(p,true));};
WebSocket.prototype.send=function(data){try{
const bytes=game(data instanceof ArrayBuffer?new Uint8Array(data):new Uint8Array(data.buffer||data));
if(!bytes)return send.call(this,data);
const view=new DataView(bytes.buffer,bytes.byteOffset,bytes.byteLength);
const base=view.getUint32(0,true)+4===bytes.byteLength?4:0;
const table=base+view.getUint32(base,true);
const vtable=table-view.getInt32(table,true);
const field=view.getUint16(vtable+4,true);
window.__sitFrames.push({t:performance.now(),type:field?view.getUint8(table+field):0});
}catch(error){window.__sitFrames.push({t:performance.now(),type:-1});}
return send.call(this,data);};return true;})()"""


def scenario_url(base: str, **query_values: str) -> str:
    parts = urlsplit(base)
    query = dict(parse_qsl(parts.query, keep_blank_values=True))
    query.update(query_values)
    return urlunsplit((parts.scheme, parts.netloc, parts.path, urlencode(query), parts.fragment))


def hud(browser: GameBrowser) -> dict:
    return browser.ev(
        "(()=>{const r=JSON.parse(window.xlqy_render());return {life:r.hud.life,"
        "life_max:r.hud.life_max,action:r.player?.action??null,t:performance.now()};})()"
    )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("url", "ws-url", "server-http-base", "asset-base", "account",
                 "password", "character"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--prelude", choices=("none", "walk", "attack"), default="none")
    parser.add_argument("--sit-seconds", type=int, default=8)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()

    # Arrange
    options.work_dir.mkdir(parents=True, exist_ok=True)
    options.out.mkdir(parents=True, exist_ok=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir.resolve())
    url = scenario_url(
        options.url,
        **{
            "asset-base": options.asset_base.rstrip("/"),
            "account": options.account,
            "password": options.password,
            "char": options.character,
            "debug-simulation": "1",
            "ws-url": options.ws_url,
            "server-http-base": options.server_http_base,
        },
    )
    report: dict[str, object] = {"status": "running", "scenario": "sit-hotkey-recovers-life"}
    try:
        browser.pw("open", url)
        browser.wait(
            "(()=>{const s=JSON.parse(window.xlqy_session_state()),"
            "r=JSON.parse(window.xlqy_render());return window.xlqy_ready===true"
            "&&s.screen==='Game'&&r.map?.ready===true&&r.player?.sprite_drawn===true;})()"
        )
        browser.ev(CAPTURE_JS)
        time.sleep(2)
        before = hud(browser)
        report["before"] = before
        assert before["life"] < before["life_max"], before

        if options.prelude == "walk":
            # Walk a short way and stop first, the usual way a player sits.
            start = browser.ev("JSON.parse(window.xlqy_render()).player.predicted")
            browser.ev("window.xlqy_cmd(" + json.dumps(
                f"walk {int(start[0]) + 96} {int(start[1]) + 48}") + ");true")
            time.sleep(4)
            report["walked"] = browser.ev("JSON.parse(window.xlqy_render()).player")

        if options.prelude == "attack":
            # Sit in the middle of a fight against a live preview monster.
            browser.ev("window.xlqy_debug?.(true);true")
            browser.ev("window.xlqy_cmd('previewactor npc-template/npc-list/山鸡');true")
            browser.wait("JSON.parse(window.xlqy_render()).entities.some(e=>e.id==='entity/npc-spawn/debug-preview/actor')")
            browser.ev("window.xlqy_cmd('attacknow entity/npc-spawn/debug-preview/actor');true")
            time.sleep(1.5)
            report["fighting"] = browser.ev("JSON.parse(window.xlqy_render()).player")

        # Act: the real Z key, the source `SitDown` hotkey.
        browser.activate()
        browser.pw("press", "z")
        samples = []
        for _ in range(options.sit_seconds):
            time.sleep(1)
            samples.append(hud(browser))
        report["samples"] = samples
        frames = browser.ev("window.__sitFrames")
        report["frames"] = frames

        # Assert
        types = [frame["type"] for frame in frames]
        assert C2S_SIT in types, f"Z sent no C2sSit: {types}"
        after_sit = types[types.index(C2S_SIT) + 1:]
        assert C2S_STAND not in after_sit, f"client stood up after Sit: {types}"
        gained = samples[-1]["life"] - before["life"]
        report["gained"] = gained
        assert gained >= 5 * 15, f"life rose only {gained} in 8 s: {samples}"
        browser.pw("screenshot", "--filename", str(options.out / "sitting.png"))
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report.setdefault("frames", browser.ev("window.__sitFrames||null"))
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        try:
            browser.pw("close")
        except RuntimeError as close_error:
            report["close_error"] = repr(close_error)
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        print(json.dumps({"status": report["status"], "gained": report.get("gained")}))


if __name__ == "__main__":
    main()
