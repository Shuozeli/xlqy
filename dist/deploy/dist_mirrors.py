"""Deploy-host mirror gate. Only an operator-owned file supplies SSH destinations."""

import hashlib
import os
import re
import shlex
import subprocess
import time
import urllib.request
import uuid
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import urlsplit

ROOT = "/srv/xlqy-dist"
SSH = ["ssh", "-oBatchMode=yes", "-oConnectTimeout=15", "-oServerAliveInterval=20"]


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def destinations(path):
    rows = [s.split() for s in path.read_text().splitlines() if s.strip() and not s.startswith("#")]
    require(rows and rows[0][0] == "channels" and len(rows[0]) > 1, "missing mandatory channels")
    nodes = {}
    for host, base in rows[1:]:
        url = urlsplit(base)
        require(re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9.-]*", host), "invalid mirror alias")
        require(url.scheme == "https" and url.hostname and not (url.username or url.password
                or url.query or url.fragment), "invalid mirror base")
        require(host not in nodes and base not in nodes.values(), "duplicate mirror")
        nodes[host] = base
    require(nodes, "empty mirror fleet")
    return set(rows[0][1:]), nodes


def read_plan(folder, phase):
    files, channels = set(), {}
    for line in (folder / (phase + ".plan")).read_text().splitlines():
        kind, name, *rest = line.split()
        if kind == "file":
            require(re.fullmatch(r"v1/(blobs/[a-f0-9]{2}/[a-f0-9]{64}\.xblob|manifests/[a-f0-9]{64}\.xsg)", name),
                    "bad mirror path")
            files.add(name)
        else:
            require(kind == "channel" and re.fullmatch(r"[a-zA-Z0-9_-]+", name)
                    and name not in channels and rest, "bad channel entry")
            path = folder / phase / "v1/channels" / (name + ".xsg")
            require(digest(path) == rest[0], "channel changed after verification")
            channels[name] = (rest[0], set(rest[1:]))
    return files, channels


class Fleet:
    def __init__(self, folder, config):
        self.folder = Path(folder)
        self.site = self.folder / "flip"
        mandatory, self.nodes = destinations(Path(config))
        old, self.previous = read_plan(self.folder, "content")
        new, self.channels = read_plan(self.folder, "flip")
        actual = {p.stem for p in (self.site / "v1/channels").glob("*.xsg")}
        require(new and mandatory <= actual == set(self.channels), "missing signed channels")
        for name, (_, backups) in self.channels.items():
            require(backups == set(self.nodes.values()), f"{name}: signed backup list differs from fleet")
        self.files = old | new
        self.files.update(p.relative_to(self.site).as_posix() for p in (self.site / "setup").glob("*") if p.is_file())
        self.small = {"v1/keys.xsg"} | {f"v1/channels/{name}.xsg" for name in actual}
        self.files.update(self.small)
        self.tree = "rel-auto-" + uuid.uuid4().hex[:12] + time.strftime("_%Y%m%dT%H%M%SZ", time.gmtime())
        self.hashes = {}
        for rel in sorted(self.files):
            path = self.site / rel
            require(path.is_file() and not path.is_symlink() and re.fullmatch(r"[a-zA-Z0-9._/-]+", rel),
                    "missing or invalid mirror input")
            self.hashes[rel] = Path(rel).stem if rel.startswith(("v1/blobs/", "v1/manifests/")) else digest(path)
        self.sums = "".join(f"{sha}  {rel}\n" for rel, sha in self.hashes.items()).encode()

    def parallel(self, fn):
        with ThreadPoolExecutor(max_workers=min(4, len(self.nodes))) as pool:
            list(pool.map(fn, self.nodes))

    def remote(self, node, command, data=None):
        return subprocess.run([*SSH, node, "set -eu; cd " + ROOT + "; " + command], input=data,
                              stdout=subprocess.PIPE, check=True, timeout=1800).stdout.decode().strip()

    def prepare(self, node):
        # No mutable file is ever written through a hard link to a live tree.
        old = self.remote(node, "readlink current")
        require(re.fullmatch(r"rel-[a-zA-Z0-9_.-]+", old), "unexpected mirror current")
        self.before[node] = old
        dest = f".candidate-{self.tree}"
        self.remote(node, f"umask 022; mkdir {dest}")
        subprocess.run(["rsync", "-rp", "--chmod=D755,F644", "--checksum", "--timeout=180", "--files-from=-",
                        "--link-dest=" + ROOT + "/" + old, "-e", shlex.join(SSH),
                        str(self.site) + "/", f"{node}:{ROOT}/{dest}/"],
                       input="".join(p + "\n" for p in sorted(self.files)).encode(), check=True)
        self.remote(node, f"cd {dest}; nice -n 15 ionice -c3 sha256sum --quiet -c -", self.sums)
        print(f"mirror {node}: {len(self.files)} SHA-256 checks passed", flush=True)

    def activate(self, node):
        old, tree = self.before[node], self.tree
        self.remote(node, f"""exec 9>.lock; flock -n 9
            test "$(readlink current)" = "{old}"
            mv .candidate-{tree} {tree}
            ln -s {tree} .next-{tree}
            mv -T .next-{tree} current
            test "$(readlink current)" = "{tree}" """)

    def verify(self, node):
        base = self.nodes[node].rstrip("/")
        def fetch(rel, start=None):
            headers = {"Accept-Encoding": "identity"}
            if start is not None:
                headers["Range"] = f"bytes={start}-"
            req = urllib.request.Request(base + "/" + rel, headers=headers)
            with urllib.request.urlopen(req, timeout=45) as res:
                require(res.url == req.full_url and res.status == (200 if start is None else 206)
                        and not res.headers.get("Content-Encoding"), "unexpected mirror response")
                return res.read(1024 * 1024)
        for rel in sorted(self.small):
            require(hashlib.sha256(fetch(rel)).hexdigest() == self.hashes[rel], "HTTPS pointer mismatch")
        big = max((p for p in self.files if p.startswith("v1/blobs/")),
                  key=lambda p: (self.site / p).stat().st_size)
        path = self.site / big
        start = max(0, path.stat().st_size - 65536)
        with path.open("rb") as f:
            f.seek(start)
            require(fetch(big, start) == f.read(), "HTTPS Range mismatch")
        print(f"mirror {node}: HTTPS keys, channels and Range verified", flush=True)

    def publish(self, check_live):
        self.before = {}
        self.parallel(self.prepare)
        check_live()
        self.parallel(self.activate)
        self.parallel(self.verify)
