"""Two-player Chrome proof: a source skill refresh cannot revive a locally hidden drop.

The only state staging is two newly created characters in the isolated SQLite
save. The drop, Assistant rejection, walk, source skill, visibility refresh,
and peer pickup all use the running game and ordinary binary gameplay paths.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import shlex
import sqlite3
import subprocess
import time
import uuid
from contextlib import closing
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
R = "JSON.parse(window.xlqy_render())"
MAP = "杭州城"
SKILL = "释家/密宗/015"
ITEM = "铁矿石"
ICON = "item-visual/128a83047b4c68d9"
ACTOR_ORIGIN = (12_256, 10_608)
PEER_ORIGIN = (12_512, 10_608)
WALK_MIDPOINT = (12_000, 10_736)
SKILL_DESTINATION = (11_680, 10_640)
SERVER_SHA256 = "f33984f55403f184354f7e1923e0d52970bbdc0e7b0d9be3cdff3fec75baec18"
# The isolated save's file name (its test-world storage namespace).
STORAGE_NAMESPACE = "xlqy3_assistant_motion_20261010w"


def load_pickup_support():
    path = Path(__file__).with_name("assistant-pickup-pwright.py")
    spec = importlib.util.spec_from_file_location("assistant_pickup_support", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


PICKUP = load_pickup_support()


def save(path: Path, data: object) -> None:
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_geometry() -> dict:
    """Guard the source-backed disconnected fixture and two-step cast geometry."""
    catalogue = json.loads((ROOT / "data/maps/obstacles/catalogue.json").read_text())
    row = next(entry for entry in catalogue["maps"] if entry["name"] == MAP)
    assert row["client_server_match"] and (row["cell_width"], row["cell_height"]) == (64, 32)
    obstacle = ROOT / "data/maps" / row["file"]
    data = obstacle.read_bytes()
    assert len(data) == row["cols"] * row["rows"] * 2

    def collision(point: tuple[int, int]) -> int:
        col, line = point[0] // 64, point[1] // 32
        offset = 2 * (line * row["cols"] + col)
        return int.from_bytes(data[offset : offset + 2], "little")

    points = (ACTOR_ORIGIN, PEER_ORIGIN, WALK_MIDPOINT, SKILL_DESTINATION)
    assert all(collision(point) == 0 for point in points)
    assert all(point[0] % 64 == 32 and point[1] % 32 == 16 for point in points)
    assert 201**2 <= (PEER_ORIGIN[0] - ACTOR_ORIGIN[0]) ** 2 < 401**2
    assert abs(WALK_MIDPOINT[0] - ACTOR_ORIGIN[0]) < 512
    assert abs(WALK_MIDPOINT[1] - ACTOR_ORIGIN[1]) < 384
    assert abs(SKILL_DESTINATION[0] - ACTOR_ORIGIN[0]) > 512
    assert abs(SKILL_DESTINATION[0] - WALK_MIDPOINT[0]) <= 400
    assert abs(SKILL_DESTINATION[1] - WALK_MIDPOINT[1]) <= 300
    assert abs(SKILL_DESTINATION[0] - WALK_MIDPOINT[0]) <= 640
    assert abs(SKILL_DESTINATION[1] - WALK_MIDPOINT[1]) <= 480
    assert abs(PEER_ORIGIN[0] - SKILL_DESTINATION[0]) < 1024
    assert abs(PEER_ORIGIN[1] - SKILL_DESTINATION[1]) < 768
    return {
        "obstacle_file": str(obstacle.relative_to(ROOT)),
        "obstacle_sha256": hashlib.sha256(data).hexdigest(),
        "actor_origin": ACTOR_ORIGIN,
        "peer_origin": PEER_ORIGIN,
        "walk_midpoint": WALK_MIDPOINT,
        "skill_destination": SKILL_DESTINATION,
        "collision_values": [collision(point) for point in points],
        "source_path_unit_proof": "source_hangzhou_unreachable_pickup_allows_a_real_nearby_refresh_excursion",
    }


def validate_isolated_backend(url: str, backend_url: str, pid: int) -> dict:
    page, backend = urlsplit(url), urlsplit(backend_url)
    query = parse_qs(page.query)
    origin = f"{backend.scheme}://{backend.netloc}"
    assert page.hostname == backend.hostname == "dev.example.com"
    assert page.port == 9391 and backend.port == 14827
    assert page.path == "/xlqy-assistant-exchange-20261010a/"
    assert query.get("debug-simulation") == ["1"]
    assert query.get("server-port") == ["14827"]
    assert query.get("asset-base") == [origin]
    assert backend.path in ("", "/") and backend.scheme == "http"
    binary = ROOT / "server/target/release/server"
    digest = sha256(binary)
    assert digest == SERVER_SHA256, digest
    process = subprocess.run(
        ["ps", "-p", str(pid), "-o", "command="],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    assert "./server/target/release/server" in process
    assert "--ws-plain-bind 100.64.0.42:14827" in process
    tokens = shlex.split(process)
    assert "--storage-url" in tokens
    storage = storage_file(tokens[tokens.index("--storage-url") + 1])
    assert storage.stem == STORAGE_NAMESPACE, "wrong isolated save"
    assert "--debug-simulation" in process
    with urlopen(Request(backend_url.rstrip("/") + "/", method="HEAD"), timeout=10) as response:
        assert response.status == 200
    return {"server_pid": pid, "server_sha256": digest, "server_command": process,
            "storage_file": str(storage)}


def storage_file(storage_url: str) -> Path:
    """The SQLite file of a `sqlite:/absolute/path` storage URL."""
    for prefix in ("sqlite://", "sqlite:"):
        if storage_url.startswith(prefix):
            path = Path(storage_url[len(prefix):])
            assert path.is_absolute(), "storage URL must name an absolute file"
            return path
    raise AssertionError("server does not use a local SQLite save")


def stored_record(storage: Path, account: str, character: str) -> tuple[int, str] | None:
    """(revision, save envelope JSON) of one stored character, if any."""
    with closing(sqlite3.connect(storage, timeout=10)) as connection:
        row = connection.execute(
            "SELECT revision, data FROM characters WHERE account = ? AND name = ?",
            (account, character),
        ).fetchone()
    return None if row is None else (int(row[0]), row[1])


def write_record(storage: Path, account: str, character: str, data: str) -> int:
    """Replace one stored envelope, bump its revision and return the new one."""
    with closing(sqlite3.connect(storage, timeout=10)) as connection, connection:
        updated = connection.execute(
            "UPDATE characters SET data = ?, revision = revision + 1 "
            "WHERE account = ? AND name = ?",
            (data, account, character),
        ).rowcount
        assert updated == 1, "staged character row vanished"
        (revision,) = connection.execute(
            "SELECT revision FROM characters WHERE account = ? AND name = ?",
            (account, character),
        ).fetchone()
    return int(revision)


def stage_fresh_character(
    storage: Path, account: str, character: str, point: tuple[int, int],
) -> dict:
    """Position only a closed, test-created record in the verified isolated save."""
    assert account.startswith("sv") and len(account) == 10
    assert character == "Art" + account[-7:]
    key = f"{account}/{character}"
    for _ in range(40):
        record = stored_record(storage, account, character)
        if record is not None and record[0] >= 1:
            break
        time.sleep(0.25)
    else:
        raise AssertionError(f"closed character was not durably saved: {key}")
    before = record[1]
    envelope = json.loads(before)
    assert envelope["format"] == "xlqy3-player" and envelope["version"] == 9
    player = envelope["player"]
    assert player["name"] == character and player["map"] == MAP
    assert tuple(player[key] for key in ("x", "y")) in (
        (18_184, 5_944), (10_015, 11_534), (17_218, 11_741), (8_142, 7_777)
    )
    # Runtime-only default fields are omitted from the versioned durable row.
    assert player.get("move_running", False) is False
    assert player.get("dead", False) is False
    original = (player["x"], player["y"])
    player["x"], player["y"] = point
    serialized = json.dumps(envelope, ensure_ascii=False, separators=(",", ":"))
    revision = write_record(storage, account, character, serialized)
    verified = json.loads(stored_record(storage, account, character)[1])
    assert verified["player"]["name"] == character
    assert (verified["player"]["x"], verified["player"]["y"]) == point
    return {
        "key": key, "from": original, "to": point,
        "revision": revision, "before_sha256": hashlib.sha256(before.encode()).hexdigest(),
        "after_sha256": hashlib.sha256(serialized.encode()).hexdigest(),
    }


def create_character(browser: GameBrowser, account: str, choice: str) -> str:
    character = "Art" + account[-7:]
    browser.pw("press", "Shift")
    browser.wait("window.xlqy_ready===true&&document.visibilityState==='visible'")
    browser.websocket_preflight()
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for field, value in (("account", account), ("password", "playpass")):
        browser.click("session.login." + field)
        for letter in value:
            browser.pw("press", letter)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice." + choice)
    browser.click("session.character-create.name")
    for letter in character:
        browser.pw("press", letter)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    assert browser.ev(R + ".hud.name") == character
    return character


def scene(browser: GameBrowser, name: str) -> dict:
    browser.activate()
    browser.ready()
    browser.wait("(()=>{const r=" + R + ";return r.map.background.ready"
                 "&&r.map.textures.failed===0&&r.actor_sprites.failed===0"
                 "&&r.actor_sprites.loaded===r.actor_count"
                 "&&r.actor_sprites.loading===0&&r.actor_sprites.not_loaded===0;})()")
    state = browser.ev(
        "(()=>{const r=" + R + ";return {visible:document.visibilityState==='visible',"
        "name:r.hud.name,map:r.map_name,map_ready:r.map.ready,background:r.map.background.ready,"
        "map_failed:r.map.textures.failed,player_sprite:r.player.sprite_drawn,"
        "confirmed:r.player.confirmed,actors:r.actor_sprites,actor_count:r.actor_count,"
        "unrendered:r.entities.filter(e=>!e.has_sprite||e.rendered_as!=='sprite')"
        ".map(e=>({id:e.id,name:e.name,frame_url:e.frame_url})),"
        "items:r.entities.filter(e=>e.kind==='item').map(e=>({id:e.id,name:e.name,"
        "item_icon:e.item_icon,frame_url:e.frame_url,x:e.world_x,y:e.world_y})),"
        "bag:r.inventory_state.bag.filter(i=>i.name==='铁矿石')"
        ".reduce((sum,i)=>sum+i.quantity,0)};})()"
    )
    assert state["visible"] and state["name"] == name and state["map"] == MAP
    assert state["map_ready"] and state["background"] and state["player_sprite"]
    assert state["map_failed"] == state["actors"]["failed"] == 0
    assert state["actors"]["loaded"] == state["actor_count"]
    assert not state["unrendered"], state
    return state


def item_on_ground(state: dict, drop_id: str) -> dict | None:
    return next((item for item in state["items"] if item["id"] == drop_id), None)


def post_drop(backend_url: str, actor: str, peer: str, batch: int) -> dict:
    url = backend_url.rstrip("/") + "/debug/simulation/pickup/showcase?" + urlencode(
        {"player": actor, "peer": peer, "batch": batch, "unreachable": "true"}
    )
    with urlopen(Request(url, method="POST"), timeout=30) as response:
        body = response.read()
        assert response.status == 204 and not body
        return {"status": response.status, "body_bytes": len(body)}


def world_pointer(browser: GameBrowser, destination: tuple[int, int]) -> dict:
    point = browser.ev(
        "(()=>{const r=" + R + ",p=r.player.confirmed,d="
        + json.dumps(destination)
        + ",b=document.querySelector('#game').getBoundingClientRect(),"
        "s=Math.min(b.width/800,b.height/600),left=b.left+(b.width-800*s)/2,"
        "top=b.top+(b.height-600*s)/2,lx=400+d[0]-p[0],ly=300+d[1]-p[1];"
        "if(lx<40||lx>760||ly<60||ly>440)throw Error('world destination outside clear pointer area');"
        "return {x:Math.round(left+lx*s),y:Math.round(top+ly*s),"
        "logical:[lx,ly],confirmed:p,destination:d};})()"
    )
    assert point["destination"] == list(destination)
    return point


def transport(browser: GameBrowser, cursor: int) -> dict:
    result = browser.ev(f"JSON.parse(window.xlqy_transport_history({cursor}))")
    assert result["gap"] is False, result
    return result


def accepted_actions(browser: GameBrowser, cursor: int) -> dict:
    result = browser.ev(f"JSON.parse(window.xlqy_action_history({cursor}))")
    assert result["gap"] is False, result
    return result


def assess(pre_cast: dict, after_cast: dict, peer_after_cast: dict,
           final_actor: dict, final_peer: dict, events: list[dict], actions: list[dict],
           peer_actions: list[dict], drop_id: str) -> dict:
    """A single final assertion gate avoids reporting an inconclusive green run."""
    assert pre_cast["confirmed"][0] > SKILL_DESTINATION[0]
    assert abs(pre_cast["confirmed"][0] - ACTOR_ORIGIN[0]) <= 512
    assert item_on_ground(pre_cast, drop_id) is None
    assert tuple(after_cast["confirmed"]) == SKILL_DESTINATION
    assert item_on_ground(after_cast, drop_id) is None
    assert item_on_ground(peer_after_cast, drop_id) is not None
    assert any(event.get("event") == "resync" and event.get("reason") == "npc_visibility"
               for event in events), events
    assert any(event.get("kind") == "skill" and event.get("result") == "accepted"
               and event.get("skill_id") == SKILL for event in actions), actions
    accepted_pickups = [event for event in peer_actions
                        if event.get("kind") == "pickup" and event.get("result") == "accepted"]
    assert len(accepted_pickups) == 1, accepted_pickups
    assert (accepted_pickups[0].get("target_id"), accepted_pickups[0].get("item_name"),
            accepted_pickups[0].get("quantity")) == (drop_id, ITEM, 2), accepted_pickups
    assert pre_cast["bag"] == after_cast["bag"] == final_actor["bag"]
    assert final_peer["bag"] - peer_after_cast["bag"] == 2
    assert item_on_ground(final_actor, drop_id) is None
    assert item_on_ground(final_peer, drop_id) is None
    return {"passed": True, "local_suppression_survived_skill_refresh": True,
            "peer_held_drop_until_pickup": True, "peer_bag_delta": 2,
            "actor_bag_delta": 0}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--backend-url", required=True)
    parser.add_argument("--server-pid", type=int, required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    work_dir, out = args.work_dir.resolve(), args.out.resolve()
    assert not work_dir.exists() and not out.exists(), "preserve prior Pwright/evidence"
    work_dir.mkdir(parents=True)
    out.mkdir(parents=True)
    report: dict[str, object] = {"status": "running", "scenario": "two-player-source-skill-pickup-visibility"}
    accounts = {role: "sv" + uuid.uuid4().hex[:8] for role in ("actor", "peer")}
    names = {role: "Art" + account[-7:] for role, account in accounts.items()}
    browsers: dict[str, GameBrowser] = {}
    try:
        report["backend"] = validate_isolated_backend(args.url, args.backend_url, args.server_pid)
        report["geometry"] = validate_geometry()
        subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
        report["chrome"] = subprocess.run(
            [E2E_CHROME, "status"], check=True, capture_output=True, text=True
        ).stdout.strip()
        report["accounts"] = accounts
        report["names"] = names

        # Arrange: create genuine source characters through the visible lobby,
        # disconnect them, then stage only their saved positions in this isolated
        # test namespace. No online player or public-service row is altered.
        for role, choice in (("actor", "warrior-female"), ("peer", "taoist-female")):
            directory = work_dir / f"create-{role}"
            directory.mkdir()
            browser = GameBrowser(directory)
            browser.pw("open", args.url)
            assert create_character(browser, accounts[role], choice) == names[role]
            browser.pw("close")
        storage = Path(report["backend"]["storage_file"])
        report["staging"] = {
            "actor": stage_fresh_character(storage, accounts["actor"], names["actor"], ACTOR_ORIGIN),
            "peer": stage_fresh_character(storage, accounts["peer"], names["peer"], PEER_ORIGIN),
        }
        for role in ("actor", "peer"):
            directory = work_dir / f"play-{role}"
            directory.mkdir()
            browser = GameBrowser(directory)
            browser.pw("open", args.url)
            browser.login(accounts[role])
            browsers[role] = browser
        actor, peer = browsers["actor"], browsers["peer"]
        report["actor_initial"] = scene(actor, names["actor"])
        report["peer_initial"] = scene(peer, names["peer"])
        assert tuple(report["actor_initial"]["confirmed"]) == ACTOR_ORIGIN
        assert tuple(report["peer_initial"]["confirmed"]) == PEER_ORIGIN

        # The fixture only primes a known learned source skill and resources;
        # the later cast is a real pointer action through the client and server.
        actor.activate()
        actor.ev("window.xlqy_cmd(" + json.dumps(f"setupskill {SKILL} 1", ensure_ascii=False) + ");true")
        actor.wait(R + ".hud.quick_skill_ids[0]===" + json.dumps(SKILL, ensure_ascii=False))
        assert scene(actor, names["actor"])["confirmed"] == list(ACTOR_ORIGIN)

        PICKUP.configure_pickup(actor, filter_enabled=False, lines=[])
        batch = int(time.time()) % 1_000_000
        drop_id = f"debug-pickup/{names['actor']}/unreachable/{names['peer']}/{batch}/0"
        report["drop_arrangement"] = post_drop(args.backend_url, names["actor"], names["peer"], batch)
        actor.wait(R + ".entities.some(e=>e.id===" + json.dumps(drop_id) + ")")
        peer.activate()
        peer.wait(R + ".entities.some(e=>e.id===" + json.dumps(drop_id) + ")")
        report["actor_drop_initial"] = scene(actor, names["actor"])
        report["peer_drop_initial"] = scene(peer, names["peer"])
        for role in ("actor", "peer"):
            item = item_on_ground(report[f"{role}_drop_initial"], drop_id)
            assert item and item["name"] == ITEM and item["item_icon"] == ICON, item
            assert item["frame_url"], item
        actor.activate()
        actor.pw("screenshot", "--filename", str(out / "01-actor-drop.png"))
        peer.activate()
        peer.pw("screenshot", "--filename", str(out / "02-peer-drop.png"))

        # Act 1: A's actual Assistant tries the disconnected route and removes
        # only its own KmNameNode; B retains the ordinary public floor item.
        actor.activate()
        PICKUP.start(actor)
        actor.wait("!" + R + ".entities.some(e=>e.id===" + json.dumps(drop_id) + ")")
        PICKUP.stop(actor)
        report["actor_suppressed"] = scene(actor, names["actor"])
        report["peer_after_suppression"] = scene(peer, names["peer"])
        assert item_on_ground(report["actor_suppressed"], drop_id) is None
        assert item_on_ground(report["peer_after_suppression"], drop_id) is not None
        assert report["actor_suppressed"]["bag"] == report["actor_drop_initial"]["bag"]

        # Act 2: a sub-threshold ordinary walk followed by the real source
        # relocation crosses the strict half-window boundary in the same map.
        actor.activate()
        walk_pointer = world_pointer(actor, WALK_MIDPOINT)
        actor.pw("hover-at", str(walk_pointer["x"]), str(walk_pointer["y"]))
        actor.pw("click-at", str(walk_pointer["x"]), str(walk_pointer["y"]), "--button", "left")
        actor.wait("(()=>{const p=" + R + ".player;return Math.abs(p.confirmed[0]-12000)<=16"
                   "&&Math.abs(p.confirmed[1]-10736)<=16&&!p.moving;})()")
        report["walk_pointer"] = walk_pointer
        report["pre_cast"] = scene(actor, names["actor"])
        assert item_on_ground(report["pre_cast"], drop_id) is None
        history_cursor = actor.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        action_cursor = actor.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        cast_pointer = world_pointer(actor, SKILL_DESTINATION)
        actor.pw("hover-at", str(cast_pointer["x"]), str(cast_pointer["y"]))
        actor.pw("click-at", str(cast_pointer["x"]), str(cast_pointer["y"]), "--button", "right")
        actor.wait("(()=>{const r=" + R + ";return r.last_action?.kind==='skill'"
                   "&&r.last_action?.skill_id===" + json.dumps(SKILL, ensure_ascii=False)
                   + "&&r.last_action?.result==='accepted';})()")
        actor.wait("(()=>{const p=" + R + ".player.confirmed;return p[0]===11680&&p[1]===10640;})()")
        report["cast_pointer"] = cast_pointer
        report["after_cast"] = scene(actor, names["actor"])
        report["transport_after_cast"] = transport(actor, history_cursor)
        report["actions_after_cast"] = accepted_actions(actor, action_cursor)
        actor.pw("screenshot", "--filename", str(out / "03-actor-after-source-skill.png"))
        report["peer_after_cast"] = scene(peer, names["peer"])
        peer.pw("screenshot", "--filename", str(out / "04-peer-before-pickup.png"))

        # Act 3: B picks the still-authoritative item through its own Assistant.
        peer_action_cursor = peer.ev("JSON.parse(window.xlqy_action_history(0)).latest")
        peer_transport_cursor = peer.ev("JSON.parse(window.xlqy_transport_history(0)).latest")
        PICKUP.configure_pickup(peer, filter_enabled=False, lines=[])
        report["peer_before_start"] = scene(peer, names["peer"])
        PICKUP.start(peer)
        peer.wait(R + f".inventory_state.bag.filter(i=>i.name==='{ITEM}')"
                  ".reduce((sum,i)=>sum+i.quantity,0)>="
                  + str(report["peer_after_cast"]["bag"] + 2))
        report["peer_after_wait"] = scene(peer, names["peer"])
        PICKUP.stop(peer)
        report["peer_pickup_actions"] = accepted_actions(peer, peer_action_cursor)
        report["peer_pickup_transport"] = transport(peer, peer_transport_cursor)
        report["final_peer"] = scene(peer, names["peer"])
        report["final_actor"] = scene(actor, names["actor"])
        report["checks"] = assess(
            report["pre_cast"], report["after_cast"], report["peer_after_cast"],
            report["final_actor"], report["final_peer"],
            report["transport_after_cast"]["events"], report["actions_after_cast"]["events"],
            report["peer_pickup_actions"]["events"],
            drop_id,
        )
        peer.activate()
        peer.pw("screenshot", "--filename", str(out / "05-peer-after-pickup.png"))
        report["status"] = "passed"
    except Exception as error:
        report.update(status="failed", error=repr(error))
        for role, browser in browsers.items():
            try:
                report[f"failure_{role}"] = scene(browser, names[role])
                browser.pw("screenshot", "--filename", str(out / f"failure-{role}.png"))
            except Exception as diagnostic_error:  # noqa: BLE001
                report[f"diagnostic_error_{role}"] = repr(diagnostic_error)
        raise
    finally:
        for browser in browsers.values():
            try:
                browser.pw("close")
            except Exception as close_error:  # noqa: BLE001
                report.setdefault("close_errors", []).append(repr(close_error))
        save(out / "report.json", report)
        print(json.dumps({"status": report["status"], "out": str(out)}, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
