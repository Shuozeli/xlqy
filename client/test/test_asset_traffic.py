"""AAA contracts for the CDP asset-traffic summaries."""

from __future__ import annotations

from gameplay_browser.asset_traffic import Phase, category, in_flight, summarize, tile_map

BASE = "http://host.test:9461"
MIRROR = "https://mirror.example.com"


def done(identifier: str, path: str, start: int, size: int, status: int = 200) -> dict:
    return {
        "kind": "done", "id": identifier, "url": BASE + path, "start": start,
        "t": start + 5, "bytes": size, "status": status, "failed": False,
    }


def test_asset_families_follow_the_static_layout() -> None:
    # Arrange
    paths = {
        "/assets/tiles/%E6%9D%AD%E5%B7%9E%E5%9F%8E/0001_f000.png": "tiles",
        "/assets/maps/67aa247b.fbs": "map",
        "/assets/img/华东/a.png": "scene",
        "/assets/npcs/sheets/x.png": "actors",
        "/assets/ui/game-hud/a.png": "ui",
        "/xlqy-bevy-native/xlqy-bevy_bg.wasm": "client",
        "/path": "server",
    }

    # Act
    families = {path: category(BASE + path) for path in paths}

    # Assert
    assert families == paths


def test_tile_requests_name_their_source_map() -> None:
    # Arrange
    url = BASE + "/assets/tiles/%E5%A4%A9%E7%9B%AE%E5%B1%B1/0003_f000.png"

    # Act
    name = tile_map(url)

    # Assert
    assert name == "天目山"


def test_a_phase_counts_requests_that_started_inside_it() -> None:
    # Arrange
    events = [
        done("1", "/assets/maps/a.fbs", 100, 1000),
        done("2", "/assets/tiles/天目山/1.png", 150, 300),
        done("3", "/assets/tiles/天目山/2.png", 260, 50),
        done("4", "/path", 120, 10),
    ]

    # Act
    summary = summarize(events, Phase("map_change", 100, 200))

    # Assert
    assert (summary["requests"], summary["bytes"]) == (3, 1310)
    assert (summary["asset_requests"], summary["asset_bytes"]) == (2, 1300)
    assert summary["tile_maps"] == ["天目山"]


def test_repeated_downloads_of_one_asset_are_counted_except_audio() -> None:
    # Arrange
    events = [
        done("1", "/assets/enemies/sheets/a.png", 10, 100),
        done("2", "/assets/enemies/sheets/a.png", 20, 100),
        done("3", "/assets/audio/music/title.mp3", 30, 5),
        done("4", "/assets/audio/music/title.mp3", 40, 5),
    ]

    # Act
    summary = summarize(events, Phase("enter_city", 0, 100))

    # Assert
    assert summary["duplicate_asset_requests"] == 1


def test_an_aborted_request_fetched_again_is_a_retry_not_a_failure() -> None:
    # Arrange: the client aborted the first request at its deadline.
    aborted = {**done("1", "/assets/index/a.xwis", 10, 0, status=0), "failed": True}
    events = [aborted, done("2", "/assets/index/a.xwis", 40, 100)]

    # Act
    summary = summarize(events, Phase("enter_city", 0, 100))

    # Assert
    assert (summary["failed"], summary["duplicate_asset_requests"]) == ([], 0)
    assert summary["retried"] == [BASE + "/assets/index/a.xwis"]


def test_an_aborted_request_fetched_again_from_a_mirror_is_a_retry() -> None:
    # Arrange: the retry moved to a mirror that mounts the tree under /web/.
    pack = "packs/" + "ab" * 16 + ".xpk"
    aborted = {**done("1", "/assets/" + pack, 10, 0, status=0), "failed": True}
    mirrored = {**done("2", "", 40, 100), "url": MIRROR + "/web/assets/" + pack}
    packs = {pack: "ui/dialogue/images"}

    # Act
    summary = summarize([aborted, mirrored], Phase("enter_city", 0, 100), packs)

    # Assert
    assert summary["failed"] == []
    assert summary["retried"] == [BASE + "/assets/ui/dialogue/images/" + pack]


def test_an_aborted_request_never_fetched_again_is_a_failure() -> None:
    # Arrange
    aborted = {**done("1", "/assets/index/a.xwis", 10, 0, status=0), "failed": True}

    # Act
    summary = summarize([aborted], Phase("enter_city", 0, 100))

    # Assert
    assert summary["failed"] == [BASE + "/assets/index/a.xwis"]


def test_an_aborted_music_blob_read_is_a_media_switch_not_a_failure() -> None:
    # Arrange: the title track's blob read is cancelled when the town music starts.
    aborted = {
        "kind": "done", "id": "1", "url": "blob:" + BASE + "/0f3c", "start": 10,
        "t": 15, "bytes": 0, "status": 0, "failed": True,
    }

    # Act
    summary = summarize([aborted], Phase("relog_portal", 0, 100))

    # Assert
    assert summary["failed"] == []
    assert summary["media_switches"] == ["blob:" + BASE + "/0f3c"]


def test_non_success_statuses_are_reported() -> None:
    # Arrange
    events = [done("1", "/assets/maps/missing.fbs", 10, 0, status=404)]

    # Act
    summary = summarize(events, Phase("startup", 0, 100))

    # Assert
    assert summary["not_ok"] == [[BASE + "/assets/maps/missing.fbs", 404]]


def test_unfinished_requests_are_in_flight() -> None:
    # Arrange
    events = [
        {"kind": "start", "id": "1", "t": 1, "url": BASE + "/a"},
        {"kind": "start", "id": "2", "t": 2, "url": BASE + "/b"},
        done("1", "/a", 1, 1),
    ]

    # Act
    pending = in_flight(events)

    # Assert
    assert pending == 1


def test_a_worker_script_blob_is_never_in_flight() -> None:
    # Arrange
    events = [{"kind": "start", "id": "1", "t": 1, "url": "blob:" + BASE + "/uuid"}]

    # Act
    pending = in_flight(events)

    # Assert
    assert pending == 0


def test_pack_requests_count_for_their_directory() -> None:
    # Arrange
    pack = "packs/" + "ab" * 16 + ".xpk"
    events = [
        done("1", "/assets/" + pack, 10, 400),
        done("2", "/assets/index/" + "cd" * 16 + ".xwis", 12, 40),
    ]
    packs = {pack: "tiles/天目山"}

    # Act
    summary = summarize(events, Phase("map_change", 0, 100), packs)

    # Assert
    assert summary["tile_maps"] == ["天目山"]
    assert summary["families"]["tiles"] == {"requests": 1, "bytes": 400}
    assert (summary["pack_requests"], summary["shard_requests"]) == (1, 1)
