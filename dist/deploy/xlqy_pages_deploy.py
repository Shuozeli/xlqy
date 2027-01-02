#!/usr/bin/env python3
"""Two-step Cloudflare Pages deploy for the XLQY distribution site.

Stdlib only (Python >= 3.9), so it runs unchanged on both the release machine
and a minimal Linux deploy host. See docs/deployment.md.

Subcommands
-----------
stage   (release machine) Build <dir>/content (assembled site with the
        channel pointers that are *currently live*) and <dir>/flip (the
        assembled site as-is, i.e. the new pointers). Both trees are hard
        links into the assembled site, so a tar stream carries the bytes
        once. When the site has setup/, renders the static download page
        (dist/site-template/index.html + 404.html) into both trees with the
        Setup file names and sizes, puts the app icon (app-icon/out/web, made
        by tools/app_icon/make.py, not in the repository) next to it, and adds the page's `_headers` rules if
        the assembled `_headers` predates them. Runs `xlqy-dist verify --site`
        on both trees, which proves that the live pointers' manifests and
        blobs are all still present.
deploy  (deploy host) Ensure the Pages project and custom domain, upload the
        content deployment, verify every file over HTTPS on the custom
        domain, then upload the flip deployment and verify the pointers.
verify  (anywhere) Remote-verify a tree against a base URL.
probe   (anywhere) Record Pages serving behaviour for one blob (encoding,
        Range, ETag/304, query-string cache bypass).

Secrets
-------
The Cloudflare token and account id are read inside this process (from
XLQY_CF_TOKEN_FILE / XLQY_CF_ACCOUNT_FILE, environment variables, or an
operator-provided secrets registry via --secrets-registry / XLQY_SECRETS_REGISTRY),
sent only as an HTTP header to api.cloudflare.com and as environment variables
to Wrangler. They never appear in argv, in output (every line is redacted), or
on disk.
"""

import argparse
import hashlib
import json
import os
import re
import secrets
import shutil
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib
from concurrent.futures import ThreadPoolExecutor

API = "https://api.cloudflare.com/client/v4"
UA = "xlqy-dist-deploy/1"
DEFAULT_REGISTRY = os.path.expanduser(
    os.environ.get("XLQY_SECRETS_REGISTRY", "~/.config/xlqy-ops/secrets-registry.md")
)
WRANGLER_VERSION = "4.155.0"  # released 2026-10-28; pinned, bump deliberately
MUTABLE_PREFIXES = ("v1/channels/", "v1/keys.xsg")
PAGE_TEMPLATE_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "site-template")
ICON_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "app-icon", "out", "web")
PAGE_ICONS = ("favicon-16.png", "favicon-32.png", "apple-touch-icon.png")
# Same text as the tail of xlqy-dist-core `site::HEADERS`.
PAGE_HEADER_RULES = "/\n  Cache-Control: no-cache\n/index.html\n  Cache-Control: no-cache\n"
# Stand-ins used when ops/deploy.env was not read; never right on a live page.
PLACEHOLDER = re.compile(r"[\w.-]*\bexample\.(?:com|org|net)\b|YOUR_[A-Z_]+")
SETUP_PATTERNS = (("MAC", "macos-arm64", ".dmg"), ("WIN", "windows-x64", ".exe"))

_SECRETS = []  # values to scrub from every line we print


def redact(text):
    for value in _SECRETS:
        if value:
            text = text.replace(value, "<redacted>")
    return text


def log(*parts):
    print(redact(" ".join(str(p) for p in parts)), flush=True)


class DeployError(Exception):
    pass


# ---------------------------------------------------------------- files ----


def tree_files(root):
    """Sorted relative paths of regular files under root (no _headers)."""
    out = []
    for dirpath, _dirs, files in os.walk(root):
        for name in files:
            rel = os.path.relpath(os.path.join(dirpath, name), root).replace(os.sep, "/")
            if rel != "_headers":
                out.append(rel)
    return sorted(out)


def file_sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def read_list(path):
    """`<sha256> <size> <path>` lines -> {path: (sha, size)}."""
    out = {}
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            for line in f:
                sha, size, rel = line.rstrip("\n").split(" ", 2)
                out[rel] = (sha, int(size))
    return out


def write_list(path, root):
    entries = {}
    with open(path + ".tmp", "w", encoding="utf-8") as f:
        for rel in tree_files(root):
            full = os.path.join(root, rel)
            entries[rel] = (file_sha256(full), os.path.getsize(full))
            f.write("%s %d %s\n" % (entries[rel][0], entries[rel][1], rel))
    os.replace(path + ".tmp", path)
    return entries


def human_size(n):
    return "%.1f MB" % (n / 1e6)


def refuse_placeholders(page, text):
    """Raise when a built page still holds the stand-in values."""
    found = sorted(set(PLACEHOLDER.findall(text)))
    if found:
        raise DeployError("%s still has placeholders: %s (load the operator deploy.env first)" % (page, ", ".join(found)))


def check_built_pages(tree):
    """refuse_placeholders for every HTML file of a built tree."""
    for rel in tree_files(tree):
        if rel.endswith(".html"):
            with open(os.path.join(tree, rel), encoding="utf-8") as f:
                refuse_placeholders(rel, f.read())


def render_pages(site, trees, template_dir, icon_dir):
    """Render index.html/404.html into every tree (one inode, hard-linked)
    and make sure `_headers` carries the page rules. Fails closed on an
    ambiguous setup/ or an unrendered field. Returns log lines."""
    setup = os.path.join(site, "setup")
    if not os.path.isdir(setup):
        return ["no setup/ in the site: download page not rendered"]
    names = sorted(n for n in os.listdir(setup) if not n.startswith("."))
    play_url = os.environ.get("XLQY_PLAY_URL", "https://play.example.com").rstrip("/")
    fields = {
        "DL_DOMAIN": os.environ.get("XLQY_DL_DOMAIN", "dl.example.com"),
        "PLAY_URL": play_url + "/",
        "PLAY_HOST": urllib.parse.urlparse(play_url).netloc or "play.example.com",
        "QQ_GROUP": os.environ.get("XLQY_QQ_GROUP", "YOUR_COMMUNITY_GROUP"),
    }
    for key, platform, ext in SETUP_PATTERNS:
        hits = [n for n in names if platform in n and n.endswith(ext)]
        if len(hits) != 1:
            raise DeployError("setup/ must hold exactly one *%s*%s, found %s" % (platform, ext, hits or "none"))
        fields[key + "_FILE"] = hits[0]
        fields[key + "_SIZE"] = human_size(os.path.getsize(os.path.join(setup, hits[0])))
    lines = []
    first = trees[0]
    for page in ("index.html", "404.html"):
        with open(os.path.join(template_dir, page), encoding="utf-8") as f:
            text = f.read()
        for key, value in fields.items():
            text = text.replace("{{%s}}" % key, value)
        if "{{" in text:
            raise DeployError("%s has unrendered fields: %s" % (page, sorted(set(re.findall(r"\{\{[^}]*\}\}", text)))))
        refuse_placeholders(page, text)
        for i, tree in enumerate(trees):
            dest = os.path.join(tree, page)
            if os.path.lexists(dest):
                os.unlink(dest)  # a hard link into the assembled site: never write through it
            if i == 0:
                with open(dest, "w", encoding="utf-8") as f:
                    f.write(text)
            else:
                os.link(os.path.join(first, page), dest)
        lines.append("rendered %s (%d bytes, sha256 %s)" % (page, len(text.encode()), file_sha256(os.path.join(first, page))[:16]))
    for name in PAGE_ICONS:
        source = os.path.join(icon_dir, name)
        if not os.path.isfile(source):
            raise DeployError("no %s: make the app icon with tools/app_icon/make.py" % source)
        shutil.copyfile(source, os.path.join(first, name))
        for tree in trees[1:]:
            os.link(os.path.join(first, name), os.path.join(tree, name))
    lines.append("setup links: %s" % ", ".join("%s=%s" % kv for kv in sorted(fields.items())))
    with open(os.path.join(first, "_headers"), encoding="utf-8") as f:
        headers = f.read()
    if "/index.html" not in headers.splitlines():
        headers = headers + ("" if headers.endswith("\n") else "\n") + PAGE_HEADER_RULES
        for i, tree in enumerate(trees):
            dest = os.path.join(tree, "_headers")
            os.unlink(dest)
            if i == 0:
                with open(dest, "w", encoding="utf-8") as f:
                    f.write(headers)
            else:
                os.link(os.path.join(first, "_headers"), dest)
        lines.append("_headers: appended the download page rules (/, /index.html no-cache)")
    return lines


def link_tree(src, dst):
    for dirpath, _dirs, files in os.walk(src):
        rel = os.path.relpath(dirpath, src)
        os.makedirs(os.path.join(dst, rel), exist_ok=True)
        for name in files:
            os.link(os.path.join(dirpath, name), os.path.join(dst, rel, name))


# ----------------------------------------------------------------- http ----


def http_get(url, headers=None, timeout=60, want_body=True):
    """GET without raising on HTTP errors. Returns (status, headers, body)."""
    req = urllib.request.Request(url, headers=dict({"User-Agent": UA}, **(headers or {})))
    try:
        resp = urllib.request.urlopen(req, timeout=timeout)
    except urllib.error.HTTPError as e:
        return e.code, e.headers, e.read() if want_body else b""
    with resp:
        return resp.status, resp.headers, resp.read() if want_body else b""


def cache_bust(url):
    return url + ("&" if "?" in url else "?") + "n=" + secrets.token_hex(8)


def fetch_live(base, rel, tolerate_unreachable):
    """Live bytes of a mutable file, or None if it does not exist (404)."""
    url = cache_bust(base.rstrip("/") + "/" + rel)
    try:
        status, _h, body = http_get(url, {"Accept-Encoding": "identity"}, timeout=30)
    except (urllib.error.URLError, socket.timeout, OSError) as e:
        if tolerate_unreachable:
            log("  live %s unreachable (%s); treating as absent (--first-deploy)" % (rel, e))
            return None
        raise DeployError("cannot fetch live %s: %s (use --first-deploy only before the domain exists)" % (rel, e))
    if status == 404:
        return None
    if status >= 500 and tolerate_unreachable:
        # A project with no deployment yet answers 522 on its custom domain.
        log("  live %s returned HTTP %d; treating as absent (--first-deploy)" % (rel, status))
        return None
    if status != 200:
        raise DeployError("live %s returned HTTP %d" % (rel, status))
    return body


def fetch_live_via_ssh(host, base, rel, tolerate_unreachable):
    """Same as fetch_live, but from the deploy host (its resolver and egress)."""
    cmd = ["ssh", host, "python3", "-", "fetch-live", "--base-url", base, "--rel", rel]
    if tolerate_unreachable:
        cmd.append("--first-deploy")
    with open(os.path.abspath(__file__), "rb") as script:
        r = subprocess.run(cmd, stdin=script, stdout=subprocess.PIPE)
    if r.returncode == 3:
        return None
    if r.returncode != 0:
        raise DeployError("fetch-live via %s failed for %s (exit %d)" % (host, rel, r.returncode))
    return r.stdout


def cmd_fetch_live(a):
    try:
        body = fetch_live(a.base_url, a.rel, a.first_deploy)
    except DeployError as e:
        print(redact(str(e)), file=sys.stderr)
        sys.exit(2)
    if body is None:
        sys.exit(3)
    sys.stdout.buffer.write(body)


def decoded(headers, body):
    enc = (headers.get("Content-Encoding") or "").lower()
    if enc in ("", "identity"):
        return body, enc
    if enc == "gzip":
        return zlib.decompress(body, 16 + zlib.MAX_WBITS), enc
    return None, enc  # br/zstd: cannot decode with the stdlib; reported as a failure


# ------------------------------------------------------------ cloudflare ----


def load_credentials(registry):
    tf, af = os.environ.get("XLQY_CF_TOKEN_FILE"), os.environ.get("XLQY_CF_ACCOUNT_FILE")
    if tf and af:
        token = open(os.path.expanduser(tf)).read().strip()
        account = open(os.path.expanduser(af)).read().strip()
    else:
        row = None
        with open(registry, encoding="utf-8") as f:
            for line in f:
                if line.startswith("| CLOUDFLARE_API_TOKEN |"):
                    row = line
                    break
        if row is None:
            raise DeployError("no CLOUDFLARE_API_TOKEN row in the secrets registry")
        token = row.split("|")[2].strip()
        m = re.search(r"on account `([0-9a-f]{32})`", row)
        if not m:
            raise DeployError("secrets registry row has no account id")
        account = m.group(1)
    if not token or not re.fullmatch(r"[0-9a-f]{32}", account):
        raise DeployError("malformed Cloudflare credentials")
    _SECRETS.extend([token, account])
    return token, account


class Cloudflare:
    def __init__(self, token, account):
        self.token, self.account = token, account

    def call(self, name, method, path, body=None, ok_missing=False):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(
            API + path.replace("{a}", self.account),
            data=data,
            method=method,
            headers={
                "Authorization": "Bearer " + self.token,
                "Content-Type": "application/json",
                "User-Agent": UA,
            },
        )
        try:
            with urllib.request.urlopen(req, timeout=60) as resp:
                status, payload = resp.status, resp.read()
        except urllib.error.HTTPError as e:
            status, payload = e.code, e.read()
        try:
            doc = json.loads(payload or b"{}")
        except ValueError:
            doc = {}
        if status == 404 and ok_missing:
            return None
        if status >= 300 or not doc.get("success", False):
            errors = ["%s %s" % (e.get("code"), e.get("message")) for e in doc.get("errors", [])]
            raise DeployError(
                "Cloudflare API call '%s' (%s %s) failed: HTTP %d %s"
                % (name, method, redact(path.replace("{a}", "<account>")), status, redact("; ".join(errors)))
            )
        return doc.get("result")


def ensure_project(cf, project, create):
    p = cf.call("get Pages project", "GET", "/accounts/{a}/pages/projects/" + project, ok_missing=True)
    if p is not None:
        log("  project %s exists (subdomain %s, production branch %s)" % (project, p.get("subdomain"), p.get("production_branch")))
        return p
    if not create:
        raise DeployError("Pages project %s does not exist (pass --create-project)" % project)
    p = cf.call(
        "create Pages project",
        "POST",
        "/accounts/{a}/pages/projects",
        {"name": project, "production_branch": "main"},
    )
    log("  created Pages project %s (subdomain %s)" % (project, p.get("subdomain")))
    return p


def ensure_domain(cf, project, subdomain, domain, zone_name):
    zones = cf.call("look up zone", "GET", "/zones?name=" + urllib.parse.quote(zone_name)) or []
    if len(zones) != 1:
        raise DeployError("zone %s not found (or ambiguous) for this token" % zone_name)
    zone = zones[0]["id"]
    _SECRETS.append(zone)
    attached = cf.call(
        "get Pages domain", "GET", "/accounts/{a}/pages/projects/%s/domains/%s" % (project, domain), ok_missing=True
    )
    if attached is None:
        attached = cf.call(
            "attach Pages domain", "POST", "/accounts/{a}/pages/projects/%s/domains" % project, {"name": domain}
        )
        log("  attached custom domain %s to %s" % (domain, project))
    else:
        log("  custom domain %s already attached (status %s)" % (domain, attached.get("status")))
    records = cf.call(
        "list DNS records", "GET", "/zones/%s/dns_records?name=%s" % (zone, urllib.parse.quote(domain))
    ) or []
    if records:
        r = records[0]
        if r.get("type") != "CNAME" or r.get("content") != subdomain:
            raise DeployError(
                "DNS %s already exists as %s -> %s; refusing to change it" % (domain, r.get("type"), r.get("content"))
            )
        log("  DNS CNAME %s -> %s exists (proxied=%s)" % (domain, subdomain, r.get("proxied")))
    else:
        cf.call(
            "create DNS CNAME",
            "POST",
            "/zones/%s/dns_records" % zone,
            {
                "type": "CNAME",
                "name": domain,
                "content": subdomain,
                "proxied": True,
                "ttl": 1,
                "comment": "XLQY distribution (Pages project %s)" % project,
            },
        )
        log("  created DNS CNAME %s -> %s (proxied)" % (domain, subdomain))


def wait_domain_active(cf, project, domain, wait_s):
    deadline, delay = time.time() + wait_s, 10
    while True:
        d = cf.call("get Pages domain", "GET", "/accounts/{a}/pages/projects/%s/domains/%s" % (project, domain))
        status = d.get("status")
        v = (d.get("validation_data") or {}).get("status")
        log("  domain status=%s validation=%s" % (status, v))
        if status == "active":
            return
        if time.time() > deadline:
            raise DeployError("custom domain %s not active after %ds (status %s)" % (domain, wait_s, status))
        time.sleep(delay)
        delay = min(delay * 2, 60)


# -------------------------------------------------------------- wrangler ----


def net_tx_bytes():
    try:
        with open("/proc/net/dev") as f:
            total = 0
            for line in f.readlines()[2:]:
                name, rest = line.split(":", 1)
                if name.strip() not in ("lo",) and not name.strip().startswith(("docker", "br-", "veth", "virbr")):
                    total += int(rest.split()[8])
            return total
    except OSError:
        return None


def wrangler_deploy(tree, project, token, account, version, label, branch="main"):
    env = dict(os.environ)
    env.update(
        {
            "CLOUDFLARE_API_TOKEN": token,
            "CLOUDFLARE_ACCOUNT_ID": account,
            "CI": "1",
            "WRANGLER_SEND_METRICS": "false",
            "NODE_OPTIONS": (env.get("NODE_OPTIONS", "") + " --dns-result-order=ipv4first --max-old-space-size=1536").strip(),
            "PATH": os.path.expanduser("~/.local/bin") + os.pathsep + env.get("PATH", ""),
        }
    )
    cmd = [
        "pnpm", "dlx", "wrangler@" + version, "pages", "deploy", tree,
        "--project-name", project, "--branch", branch, "--commit-dirty=true",
        "--commit-message", label,
    ]
    log("  $ " + " ".join(cmd))
    tx0, t0 = net_tx_bytes(), time.time()
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    lines = []
    for line in proc.stdout:
        line = redact(line.rstrip("\n"))
        lines.append(line)
        if line.strip():
            print("    | " + line, flush=True)
    rc = proc.wait()
    tx1 = net_tx_bytes()
    if rc != 0:
        raise DeployError("wrangler pages deploy (%s) exited %d" % (label, rc))
    out = "\n".join(lines)
    m = re.search(r"Uploaded (\d+) files?(?: \((\d+) already uploaded\))?", out)
    url = re.search(r"https://[0-9a-f]{8}\.[a-z0-9-]+\.pages\.dev", out)
    return {
        "uploaded": int(m.group(1)) if m else None,
        "already": int(m.group(2) or 0) if m else None,
        "url": url.group(0) if url else None,
        "seconds": round(time.time() - t0, 1),
        "tx_bytes": (tx1 - tx0) if tx0 is not None and tx1 is not None else None,
    }


# ---------------------------------------------------------------- verify ----


def verify_page(base, tree, rel, attempts):
    """index.html is served at / (200, text/html, no-cache); 404.html is the
    body of any missing path (status 404)."""
    if rel == "index.html":
        url, want_status = cache_bust(base.rstrip("/") + "/"), 200
    else:
        url, want_status = base.rstrip("/") + "/v1/not-found-" + secrets.token_hex(8), 404
    want = open(os.path.join(tree, rel), "rb").read()
    last = None
    for i in range(attempts):
        try:
            status, h, body = http_get(url, {"Accept-Encoding": "identity"}, timeout=60)
        except (urllib.error.URLError, socket.timeout, OSError) as e:
            status, h, body = None, {}, b""
            last = "network error %s" % e
        if status is not None:
            problems = []
            if status != want_status:
                problems.append("HTTP %d (want %d)" % (status, want_status))
            if not (h.get("Content-Type") or "").startswith("text/html"):
                problems.append("Content-Type %r" % h.get("Content-Type"))
            if rel == "index.html" and "no-cache" not in (h.get("Cache-Control") or ""):
                problems.append("Cache-Control %r" % h.get("Cache-Control"))
            if body != want:
                problems.append("body differs (%d bytes)" % len(body))
            if not problems:
                return None
            last = "; ".join(problems)
        if i + 1 < attempts:
            time.sleep(min(5 * (i + 1), 30))
    return "%s: %s" % (rel, last)


def verify_one(base, tree, rel, attempts, cache_bust_mutable=True):
    if rel in ("index.html", "404.html"):
        return verify_page(base, tree, rel, attempts)
    url = base.rstrip("/") + "/" + urllib.parse.quote(rel)
    if cache_bust_mutable and rel.startswith(MUTABLE_PREFIXES):
        url = cache_bust(url)
    local = os.path.join(tree, rel)
    want_sha, want_size = file_sha256(local), os.path.getsize(local)
    last = None
    for i in range(attempts):
        try:
            status, h, body = http_get(url, {"Accept-Encoding": "br, gzip"}, timeout=120)
        except (urllib.error.URLError, socket.timeout, OSError) as e:
            status, h, body = None, {}, b""
            last = "network error %s" % e
        if status == 200:
            data, enc = decoded(h, body)
            ctype = h.get("Content-Type")
            problems = []
            if enc:
                problems.append("Content-Encoding %s" % enc)
            if ctype != ("image/png" if rel in PAGE_ICONS else "application/octet-stream"):
                problems.append("Content-Type %r" % ctype)
            if data is None or len(data) != want_size or hashlib.sha256(data).hexdigest() != want_sha:
                problems.append("bytes differ (%s bytes on the wire)" % len(body))
            if not problems:
                return None
            last = "; ".join(problems)
            if data is not None and hashlib.sha256(data).hexdigest() == want_sha:
                return "%s: %s" % (rel, last)  # right bytes, wrong headers: retrying will not help
        elif status is not None:
            last = "HTTP %d" % status
        if i + 1 < attempts:
            time.sleep(min(5 * (i + 1), 30))
    return "%s: %s" % (rel, last)


def remote_verify(base, tree, only=None, attempts=12, workers=4):
    files = [f for f in tree_files(tree) if only is None or f in only]
    t0 = time.time()
    with ThreadPoolExecutor(max_workers=workers) as pool:
        failures = [r for r in pool.map(lambda f: verify_one(base, tree, f, attempts), files) if r]
    total = sum(os.path.getsize(os.path.join(tree, f)) for f in files)
    log("  remote verify %s: %d files, %d bytes, %.1fs, %d failures" % (base, len(files), total, time.time() - t0, len(failures)))
    for f in failures:
        log("    FAIL " + f)
    return failures


def probe(base, tree):
    """Measure Pages serving behaviour on the largest blob of the tree."""
    blobs = [f for f in tree_files(tree) if f.startswith("v1/blobs/")]
    if not blobs:
        return []
    rel = max(blobs, key=lambda f: os.path.getsize(os.path.join(tree, f)))
    url = base.rstrip("/") + "/" + rel
    size = os.path.getsize(os.path.join(tree, rel))
    out = ["probe %s (%d bytes)" % (rel, size)]
    keep = ("Content-Type", "Content-Encoding", "Content-Length", "Cache-Control", "ETag", "Accept-Ranges",
            "CF-Cache-Status", "X-Content-Type-Options", "Access-Control-Allow-Origin", "Age")
    for label, hdrs in (("br,gzip", {"Accept-Encoding": "br, gzip"}),
                        ("identity", {"Accept-Encoding": "identity"}),
                        ("range 0-1023", {"Range": "bytes=0-1023", "Accept-Encoding": "identity"}),
                        ("range 1000000-", {"Range": "bytes=1000000-", "Accept-Encoding": "identity"})):
        status, h, body = http_get(url, hdrs, timeout=120)
        out.append("  %-15s HTTP %d body=%d %s" % (label, status, len(body), {k: h.get(k) for k in keep if h.get(k)}))
        if label == "identity":
            etag = h.get("ETag")
    if etag:
        status, h, body = http_get(url, {"If-None-Match": etag, "Accept-Encoding": "identity"}, timeout=60)
        out.append("  %-15s HTTP %d body=%d" % ("If-None-Match", status, len(body)))
    status, h, body = http_get(cache_bust(url), {"Accept-Encoding": "identity"}, timeout=120)
    out.append("  %-15s HTTP %d body=%d sha_ok=%s cf-cache=%s" % (
        "?n=random", status, len(body), hashlib.sha256(body).hexdigest() == file_sha256(os.path.join(tree, rel)),
        h.get("CF-Cache-Status")))
    for rel2 in ("v1/keys.xsg", "v1/does-not-exist.xsg"):
        status, h, _b = http_get(cache_bust(base.rstrip("/") + "/" + rel2), {"Accept-Encoding": "br, gzip"})
        out.append("  %-15s HTTP %d %s" % (rel2, status, {k: h.get(k) for k in keep if h.get(k)}))
    return out


# -------------------------------------------------------------- commands ----


def cmd_stage(a):
    site, out = os.path.abspath(a.site), os.path.abspath(a.out)
    if os.path.exists(out):
        raise DeployError("%s exists; stage writes a fresh directory" % out)
    if os.path.exists(os.path.join(site, "v1/channels")):
        channels = sorted(n for n in os.listdir(os.path.join(site, "v1/channels")) if n.endswith(".xsg"))
    else:
        channels = []
    os.makedirs(out)
    link_tree(site, os.path.join(out, "flip"))
    link_tree(site, os.path.join(out, "content"))
    for line in render_pages(site, [os.path.join(out, "content"), os.path.join(out, "flip")], a.page_template_dir, a.icon_dir):
        log("  page: " + line)
    lines = []
    for name in channels:
        rel = "v1/channels/" + name
        if a.via_ssh:
            live = fetch_live_via_ssh(a.via_ssh, a.live_base_url, rel, a.first_deploy)
        else:
            live = fetch_live(a.live_base_url, rel, a.first_deploy)
        dest = os.path.join(out, "content", rel)
        os.unlink(dest)
        if live is None:
            lines.append("absent %s" % rel)
        else:
            with open(dest, "wb") as f:
                f.write(live)
            lines.append("%s %s" % (hashlib.sha256(live).hexdigest(), rel))
        log("  content keeps live %s" % lines[-1])
    with open(os.path.join(out, "live-channels.txt"), "w") as f:
        f.write("\n".join(lines) + ("\n" if lines else ""))
    for tree in ("content", "flip"):
        cmd = [a.xlqy_dist, "verify", "--site", os.path.join(out, tree)]
        for pub in a.root_pub:
            cmd += ["--root-pub", pub]
        if a.with_mirrors:
            cmd += ["--mirror-plan", os.path.join(out, tree + ".plan")]
        log("  $ " + " ".join(cmd))
        subprocess.run(cmd, check=True)
    shutil.copy2(os.path.abspath(__file__), os.path.join(out, "xlqy_pages_deploy.py"))
    shutil.copy2(os.path.join(os.path.dirname(os.path.abspath(__file__)), "dist_mirrors.py"), out)
    log("staged %s (content: live pointers, flip: new pointers)" % out)


def live_state(base, d, tolerate):
    """'staged' if the live pointers still equal the staged (old) ones,
    'flipped' if they already equal flip/ (a completed run), else raise."""
    staged_ok = flipped_ok = True
    for line in open(os.path.join(d, "live-channels.txt")).read().splitlines():
        want, rel = line.split(" ", 1)
        live = fetch_live(base, rel, tolerate)
        have = "absent" if live is None else hashlib.sha256(live).hexdigest()
        staged_ok &= have == want
        flipped_ok &= have == file_sha256(os.path.join(d, "flip", rel))
        if not (have == want or flipped_ok):
            raise DeployError("live %s changed since stage (%s, staged %s); re-stage" % (rel, have[:12], want[:12]))
    return "staged" if staged_ok else "flipped"


def cmd_deploy(a):
    # Reject placeholder-tainted staged trees before touching deploy-host state.
    d = os.path.abspath(a.dir)
    check_built_pages(os.path.join(d, "content"))
    check_built_pages(os.path.join(d, "flip"))
    # Serialize releases on the deploy host, including the mirror switch.
    import fcntl
    state_dir = os.path.expanduser(getattr(a, "state_dir", "~/.local/state/xlqy-pages-deploy"))
    os.makedirs(state_dir, exist_ok=True)
    with open(os.path.join(state_dir, a.project + ".lock"), "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        config = os.path.join(state_dir, a.project + "-mirrors.conf")
        fleet = None
        if os.path.isfile(config) or os.path.exists(os.path.join(a.dir, "flip.plan")):
            from dist_mirrors import Fleet
            fleet = Fleet(a.dir, config)
        deploy_locked(a, fleet)


def deploy_locked(a, fleet):
    d = os.path.abspath(a.dir)
    content, flip = os.path.join(d, "content"), os.path.join(d, "flip")
    check_built_pages(content)
    check_built_pages(flip)
    base = "https://" + a.domain
    report = ["deploy %s -> project %s, domain %s, %s" % (d, a.project, a.domain, time.strftime("%Y-%m-%dT%H:%M:%S%z"))]
    token, account = load_credentials(a.secrets_registry)
    cf = Cloudflare(token, account)
    log("[1/6] token check")
    cf.call("verify account token", "GET", "/accounts/{a}/tokens/verify")
    log("[2/6] project")
    project = ensure_project(cf, a.project, a.create_project)
    log("[3/6] custom domain")
    ensure_domain(cf, a.project, project.get("subdomain") or a.project + ".pages.dev", a.domain, a.zone)
    if not a.first_deploy:
        wait_domain_active(cf, a.project, a.domain, a.domain_wait)
    state_dir = os.path.expanduser(a.state_dir)
    os.makedirs(state_dir, exist_ok=True)
    deployed_path = os.path.join(state_dir, "%s-deployed.txt" % a.project)
    previous = read_list(deployed_path)

    if live_state(base, d, a.first_deploy) == "flipped":
        log("[4/6] live pointers already equal flip/: this run completed before")
        if fleet:
            fleet.publish(lambda: live_state(base, d, a.first_deploy))
        flip_entries = write_list(os.path.join(d, "flip-files.txt"), flip)
        if a.force_upload:
            r = wrangler_deploy(flip, a.project, token, account, a.wrangler_version, "xlqy-dist re-run " + os.path.basename(d))
            log("  forced re-upload: %s; wrangler uploaded=%s already=%s; interface tx=%s B; %.1fs" % (
                r["url"], r["uploaded"], r["already"], r["tx_bytes"], r["seconds"]))
        else:
            log("  nothing to upload (pass --force-upload to redeploy flip/ anyway)")
        if remote_verify(base, flip):
            raise DeployError("live site does not match flip/")
        with open(deployed_path + ".tmp", "w") as f:
            f.writelines("%s %d %s\n" % (v[0], v[1], p) for p, v in sorted(flip_entries.items()))
        os.replace(deployed_path + ".tmp", deployed_path)
        log("DONE (idempotent re-run)")
        return

    log("[4/6] content deployment (pointers unchanged)")
    entries = write_list(os.path.join(d, "content-files.txt"), content)
    new = {p: v for p, v in entries.items() if previous.get(p) != v}
    new_unique = {v[0]: v[1] for v in new.values()}
    log("  %d files, %d bytes; new vs last deploy: %d files, %d bytes (%d unique)" % (
        len(entries), sum(s for _h, s in entries.values()), len(new), sum(new_unique.values()), len(new_unique)))
    r = wrangler_deploy(content, a.project, token, account, a.wrangler_version, "xlqy-dist content " + os.path.basename(d))
    report.append("content deployment: %s; wrangler uploaded=%s already=%s; predicted new bytes=%d; interface tx=%s B; %.1fs" % (
        r["url"], r["uploaded"], r["already"], sum(new_unique.values()), r["tx_bytes"], r["seconds"]))
    log("  " + report[-1])
    wait_domain_active(cf, a.project, a.domain, a.domain_wait)
    only = set(new) if a.new_only and previous else None
    if remote_verify(base, content, only=only):
        raise DeployError("remote verify of the content deployment failed; pointers NOT flipped")
    report.append("content remote verify OK (%s)" % ("new files only" if only is not None else "all files"))
    report.extend(probe(base, content))
    for line in report[-8:]:
        log("  " + line)
    with open(deployed_path + ".tmp", "w") as f:
        f.writelines("%s %d %s\n" % (v[0], v[1], p) for p, v in sorted(entries.items()))
    os.replace(deployed_path + ".tmp", deployed_path)
    if a.content_only:
        # Mirror-first releases (docs/china-mirror.md §2): new blobs and
        # manifests are live, the old pointers still are; sync the backup
        # mirror, then re-run this run without --content-only to flip.
        report.append("content only: pointers NOT flipped")
        with open(os.path.join(d, "report.txt"), "w") as f:
            f.write(redact("\n".join(report)) + "\n")
        log("DONE (content only; pointers NOT flipped: re-run without --content-only to flip)")
        return

    if fleet:
        log("Verifying all configured mirrors before flipping the primary")
        fleet.publish(lambda: live_state(base, d, a.first_deploy))
        report.append("mirror hashes, HTTPS pointers and Range OK: %d nodes" % len(fleet.nodes))
    live_state(base, d, a.first_deploy)
    log("[5/6] flip deployment (new pointers)")
    flip_entries = write_list(os.path.join(d, "flip-files.txt"), flip)
    changed = sorted(p for p, v in flip_entries.items() if entries.get(p) != v)
    log("  files differing from content: %s" % (changed or "none"))
    if not changed:
        report.append("flip: nothing to change (pointers already equal)")
    else:
        r = wrangler_deploy(flip, a.project, token, account, a.wrangler_version, "xlqy-dist flip " + os.path.basename(d))
        report.append("flip deployment: %s; wrangler uploaded=%s already=%s; interface tx=%s B; %.1fs" % (
            r["url"], r["uploaded"], r["already"], r["tx_bytes"], r["seconds"]))
        log("  " + report[-1])
    log("[6/6] verify pointers on %s" % base)
    if remote_verify(base, flip, only=set(changed) | {"v1/keys.xsg"}, attempts=24):
        raise DeployError("flip deployed but the live pointers do not match yet; re-run verify")
    with open(deployed_path + ".tmp", "w") as f:
        f.writelines("%s %d %s\n" % (v[0], v[1], p) for p, v in sorted(flip_entries.items()))
    os.replace(deployed_path + ".tmp", deployed_path)
    report.append("flip remote verify OK: %s" % ", ".join(changed or ["(no change)"]))
    with open(os.path.join(d, "report.txt"), "w") as f:
        f.write(redact("\n".join(report)) + "\n")
    log("DONE; report at %s" % os.path.join(d, "report.txt"))


def cmd_verify(a):
    sys.exit(1 if remote_verify(a.base_url, os.path.abspath(a.tree)) else 0)


def cmd_probe(a):
    for line in probe(a.base_url, os.path.abspath(a.tree)):
        log(line)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("stage")
    s.add_argument("--site", required=True, help="output of `xlqy-dist assemble`")
    s.add_argument("--out", required=True)
    s.add_argument("--live-base-url", default="https://" + os.environ.get("XLQY_DL_DOMAIN", "dl.example.com"))
    s.add_argument("--root-pub", action="append", required=True)
    s.add_argument("--xlqy-dist", default="xlqy-dist")
    s.add_argument("--first-deploy", action="store_true", help="tolerate an unreachable live site")
    s.add_argument("--with-mirrors", action="store_true",
                   default=os.environ.get("XLQY_DIST_REQUIRE_MIRRORS") == "1",
                   help="stage verified file lists for the required deploy-host mirrors")
    s.add_argument("--via-ssh", help="fetch the live pointers from this ssh host instead of locally")
    s.add_argument("--page-template-dir", default=PAGE_TEMPLATE_DIR, help="index.html/404.html templates")
    s.add_argument("--icon-dir", default=ICON_DIR, help="the web folder made by tools/app_icon/make.py")
    s.set_defaults(fn=cmd_stage)
    s = sub.add_parser("fetch-live", help="internal: print live bytes of one mutable file (exit 3 = absent)")
    s.add_argument("--base-url", required=True)
    s.add_argument("--rel", required=True)
    s.add_argument("--first-deploy", action="store_true")
    s.set_defaults(fn=cmd_fetch_live)
    s = sub.add_parser("deploy")
    s.add_argument("--dir", required=True, help="a staged directory (content/, flip/, live-channels.txt)")
    s.add_argument("--project", default="xlqy-dist")
    s.add_argument("--domain", default=os.environ.get("XLQY_DL_DOMAIN", "dl.example.com"))
    s.add_argument("--zone", default=os.environ.get("XLQY_DOMAIN_ZONE", "example.com"))
    s.add_argument("--create-project", action="store_true")
    s.add_argument("--first-deploy", action="store_true")
    s.add_argument("--new-only", action="store_true", help="remote-verify only files new since the last deploy")
    s.add_argument("--force-upload", action="store_true", help="on a completed run, redeploy flip/ anyway")
    s.add_argument("--content-only", action="store_true",
                   help="stop after the verified content deployment; do not flip the pointers")
    s.add_argument("--domain-wait", type=int, default=1800)
    s.add_argument("--wrangler-version", default=WRANGLER_VERSION)
    s.add_argument("--secrets-registry", default=DEFAULT_REGISTRY)
    s.add_argument("--state-dir", default="~/xlqy-dist-deploy/state")
    s.set_defaults(fn=cmd_deploy)
    for name, fn in (("verify", cmd_verify), ("probe", cmd_probe)):
        s = sub.add_parser(name)
        s.add_argument("--base-url", default="https://" + os.environ.get("XLQY_DL_DOMAIN", "dl.example.com"))
        s.add_argument("--tree", required=True)
        s.set_defaults(fn=fn)
    a = p.parse_args()
    try:
        a.fn(a)
    except (DeployError, subprocess.SubprocessError, ValueError, OSError) as e:
        log("ERROR: %s" % e)
        sys.exit(2)


if __name__ == "__main__":
    main()
