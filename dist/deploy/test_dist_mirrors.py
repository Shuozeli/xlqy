"""Local mirror-gate tests. No deploy credentials or external destinations."""
import hashlib
import sys
from pathlib import Path
from unittest.mock import Mock

import pytest

sys.path.insert(0, str(Path(__file__).parent))
import dist_mirrors as mirrors
import xlqy_pages_deploy as pages


@pytest.fixture
def run(tmp_path):
    aliases = {"first": "https://a.example.com/dist/", "second": "https://b.example.com/dist/"}
    config = tmp_path / "mirrors.conf"
    config.write_text("channels android stable beta\n" + "".join(
        f"{host} {url}\n" for host, url in aliases.items()))
    for phase in ("content", "flip"):
        root = tmp_path / phase / "v1"
        (root / "channels").mkdir(parents=True)
        (root / "keys.xsg").write_bytes(b"keys")
        with (tmp_path / (phase + ".plan")).open("w") as plan:
            for name in ("android", "stable", "beta"):
                pointer = root / "channels" / (name + ".xsg")
                pointer.write_bytes(phase.encode())
                print("channel", name, mirrors.digest(pointer), *aliases.values(), file=plan)
            key = hashlib.sha256(phase.encode()).hexdigest()
            rel = f"v1/blobs/{key[:2]}/{key}.xblob"
            blob = tmp_path / "flip" / rel
            blob.parent.mkdir(exist_ok=True, parents=True)
            blob.write_bytes(phase.encode())
            print("file", rel, file=plan)
    return tmp_path, config


def test_two_hosts_and_previous_content_survive(run):
    fleet = mirrors.Fleet(*run)
    assert len(fleet.files) == 6
    events = []
    for action in ("prepare", "activate", "verify"):
        setattr(fleet, action, lambda host, a=action: events.append((a, host)))
    fleet.publish(lambda: events.append(("live", "")))
    assert [a for a, _ in events] == ["prepare"] * 2 + ["live"] + ["activate"] * 2 + ["verify"] * 2
    assert {host for a, host in events if a == "verify"} == {"first", "second"}


@pytest.mark.parametrize("fault", ["missing", "stale", "duplicate", "config", "removed"])
def test_bad_inputs_fail_before_network(run, fault):
    root, config = run
    plan = root / "flip.plan"
    if fault == "missing":
        plan.write_text(plan.read_text().replace(" https://b.example.com/dist/", "", 1))
    elif fault == "duplicate":
        config.write_text(config.read_text().replace("second ", "first "))
    elif fault == "config":
        config.unlink()
    elif fault == "removed":
        (root / "flip/v1/channels/beta.xsg").unlink()
    else:
        (root / "flip/v1/channels/android.xsg").write_bytes(b"other")
    with pytest.raises((OSError, ValueError)):
        mirrors.Fleet(*run)


@pytest.mark.parametrize("fault", ["prepare", "check_live", "verify"])
def test_failure_does_not_complete_release(run, fault):
    fleet = mirrors.Fleet(*run)
    fleet.prepare, fleet.activate, fleet.verify = Mock(), Mock(), Mock()
    check_live = Mock()
    trigger = check_live if fault == "check_live" else getattr(fleet, fault)
    trigger.side_effect = ValueError("failed")
    with pytest.raises(ValueError):
        fleet.publish(check_live)
    if fault != "verify":
        fleet.activate.assert_not_called()


def test_deploy_host_requires_plan_even_if_client_omitted_flag(run, monkeypatch):
    root, config = run
    config.rename(root / "test-mirrors.conf")
    (root / "flip.plan").unlink()
    deploy = Mock()
    monkeypatch.setattr(pages, "deploy_locked", deploy)
    with pytest.raises(OSError):
        pages.cmd_deploy(Mock(dir=root, state_dir=root, project="test"))
    deploy.assert_not_called()


def test_single_bad_https_check_prevents_primary_pointer_flip(run, monkeypatch):
    root, _ = run
    args = Mock(dir=str(root), state_dir=str(root), project="test", domain="dl.example.com",
                zone="example.com", content_only=False, new_only=True, first_deploy=False)
    for fn in ("check_built_pages", "Cloudflare", "ensure_project", "ensure_domain",
               "wait_domain_active", "log"):
        monkeypatch.setattr(pages, fn, Mock())
    monkeypatch.setattr(pages, "load_credentials", Mock(return_value=("test", "test")))
    monkeypatch.setattr(pages, "live_state", Mock(return_value="staged"))
    monkeypatch.setattr(pages, "probe", Mock(return_value=[]))
    monkeypatch.setattr(pages, "remote_verify", Mock(return_value=[]))
    monkeypatch.setattr(pages, "write_list", Mock(return_value={}))
    upload = Mock(return_value=dict(url="test", uploaded=0, already=0, tx_bytes=0, seconds=1))
    monkeypatch.setattr(pages, "wrangler_deploy", upload)
    fleet = mirrors.Fleet(*run)
    fleet.prepare, fleet.activate = Mock(), Mock()

    def verify(node):
        if node == "second":
            raise ValueError("HTTPS pointer mismatch")

    fleet.verify = verify
    with pytest.raises(ValueError, match="HTTPS pointer mismatch"):
        pages.deploy_locked(args, fleet)
    assert [call.args[0] for call in upload.call_args_list] == [str(root / "content")]
    assert fleet.activate.call_count == 2
    assert not (root / "report.txt").exists()
