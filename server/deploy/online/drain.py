"""Stop the running server gracefully and enforce a quiet interval before activation.

Run from an isolated staging directory. A receipt binds the current boot,
service stop time, revision and port to the observed monotonic interval.
A failed check never starts a server or attempts a rollback.
"""

import argparse
import fcntl
import os
import re
import subprocess as sp
import time
from pathlib import Path

UNIT = "xlqy-server.service"
ROOT = Path("/opt/xlqy/current")
HERE = Path(__file__).resolve().parent
STAMP = HERE / "QUIET"
BAKE = 120


def require(ok, msg):
    if not ok:
        raise SystemExit(msg)


def output(*args):
    return sp.check_output(args, text=True, stderr=sp.PIPE).strip()


def state():
    props = "ActiveState,MainPID,Result,InactiveEnterTimestampMonotonic,InvocationID,ExecMainStatus,KillSignal"
    return dict(
        line.split("=", 1)
        for line in output("systemctl", "show", UNIT, "-p", props).splitlines()
    )


def sockets(port, mode):
    return output("ss", "-Hnt", "state", mode, "sport = :" + str(port)).splitlines()


def expected(revision):
    require((ROOT / "REVISION").read_text().strip() == revision, "release changed")


def ready(revision, port):
    expected(revision)
    st = state()
    require(
        st["ActiveState"] == "active" and st["KillSignal"] == "15",
        "old service not ready",
    )
    pid = int(st["MainPID"])
    require(
        pid > 1 and Path(f"/proc/{pid}/exe").samefile(ROOT / "server"), "wrong process"
    )
    require(len(sockets(port, "listening")) == 1, "listener changed")
    require(re.fullmatch("[0-9a-f]{32}", st["InvocationID"]), "no invocation")
    require(not STAMP.exists(), "use a new audit directory")
    print(
        "verified active service; connected sockets:",
        len(sockets(port, "established")),
        flush=True,
    )
    return st


def quiet(revision, port):
    expected(revision)
    st = state()
    require(
        st["ActiveState"] == "inactive"
        and st["Result"] == "success"
        and st["MainPID"] == "0"
        and st["ExecMainStatus"] == "0",
        "stop not clean",
    )
    require(
        not sockets(port, "listening") and not sockets(port, "established"),
        "socket remains",
    )
    token = int(st["InactiveEnterTimestampMonotonic"])
    require(token > 0, "no stop timestamp")
    return (Path("/proc/sys/kernel/random/boot_id").read_text().strip(), str(token))


def saved(log):
    # A forced release also contains "every session saved". Require the clean path.
    lines = re.sub(r"\x1b\[[\d;]*m", "", log)
    require(
        "server stopping: saving every session before the restart" in lines,
        "no save phase",
    )
    require("server stopping: every session saved" in lines, "no completion")
    require(
        not re.search(
            r"still unsaved|after forcing|before the restart failed|\bERROR\b|panicked|failed to (save|persist|flush)",
            lines,
            re.IGNORECASE,
        ),
        "save needs review",
    )


def journal(old, since):
    output("journalctl", "--sync")
    logs = output(
        "journalctl",
        "--since",
        "@" + str(since),
        "--no-pager",
        "-o",
        "cat",
        "_SYSTEMD_INVOCATION_ID=" + old["InvocationID"],
        "_PID=" + old["MainPID"],
    )
    saved(logs)


def observe(probe, clock=time.monotonic, wait=time.sleep):
    """Start timing after the first clean probe. Recheck even after a delayed wakeup."""
    token = probe()
    start = clock()
    while True:
        left = BAKE - (clock() - start)
        if left <= 0:
            break
        wait(min(3, left))
        require(probe() == token, "stop state changed during bake")
    require(probe() == token, "end state changed")
    return token, start, clock()


def verify(revision, port):
    require(STAMP.is_file(), "no completed drain")
    boot, token, start, end, rev, p = STAMP.read_text().split()
    require(
        rev == revision
        and p == str(port)
        and 0 < float(start) <= float(end) - BAKE
        and float(end) <= time.monotonic(),
        "invalid bake receipt",
    )
    require((boot, token) == quiet(revision, port), "stale bake receipt")
    print("bake verified", int(float(end) - float(start)), "seconds", flush=True)


def drain(revision, port, at):
    require(at and at <= time.time() < at + 90, "outside approved stop time")
    old = ready(revision, port)
    since = int(time.time())
    output("systemctl", "stop", UNIT)
    journal(old, since)
    print(
        "clean save confirmed; checking zero connections for",
        BAKE,
        "seconds",
        flush=True,
    )
    token, start, end = observe(lambda: quiet(revision, port))
    journal(old, since)
    with STAMP.open("x") as f:
        print(*token, start, end, revision, port, file=f)
        f.flush()
        os.fsync(f.fileno())
    verify(revision, port)


if __name__ == "__main__":
    os.umask(0o077)
    ap = argparse.ArgumentParser()
    ap.add_argument("action", choices=("check", "drain", "verify"))
    ap.add_argument("revision")
    ap.add_argument("port", type=int)
    ap.add_argument("--at", type=int)
    args = ap.parse_args()
    require(
        0 < args.port < 65536
        and args.revision.strip() == args.revision
        and len(args.revision.split()) == 1,
        "invalid revision or port",
    )
    with (HERE / ".maintenance.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if args.action == "check":
            ready(args.revision, args.port)
        elif args.action == "drain":
            drain(args.revision, args.port, args.at)
        else:
            verify(args.revision, args.port)
