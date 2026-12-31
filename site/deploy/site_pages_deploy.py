#!/usr/bin/env python3
"""Cloudflare Pages deploy for the static game website.

Stdlib only; runs on a minimal Linux deploy host and locally. It reuses the
token handling, Cloudflare API client, Wrangler wrapper and domain polling of
dist/deploy/xlqy_pages_deploy.py, which the wrapper copies next to this file.
See docs/deployment.md.

Subcommands
-----------
gate    Static checks on a built tree (no .json path, every file <= 25 MiB,
        _headers present, file count well below 20,000) and, with
        --check-links, that every download link in the HTML
        answers 200 (no dead download buttons).
deploy  gate + --check-links, ensure project and custom domain (+ proxied
        CNAME), wrangler pages deploy, wait for the domain, remote verify.
verify  Remote verify a tree against a base URL (every file byte-for-byte,
        HTML as text/html, no JSON content type, 404 page, security headers).

Secrets are read inside this process only (see xlqy_pages_deploy.load_credentials)
and every printed line is redacted.
"""

import argparse
import gzip
import hashlib
import os
import re
import secrets
import socket
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import xlqy_pages_deploy as dp  # noqa: E402  (copied next to this script)

UA = "xlqy-site-deploy/1"
MAX_FILE = 25 * 1024 * 1024
MAX_FILES = 19000
LINK_HOSTS = (os.environ.get("XLQY_DL_DOMAIN", "dl.example.com"),)
EXPECTED_TYPES = {
    ".html": "text/html",
    ".css": "text/css",
    ".js": "application/javascript",
    ".png": "image/png",
    ".webp": "image/webp",
    ".svg": "image/svg+xml",
    ".mp4": "video/mp4",
    ".txt": "text/plain",
}
log = dp.log
DeployError = dp.DeployError


def all_files(root):
    out = []
    for dirpath, _dirs, files in os.walk(root):
        for name in files:
            out.append(os.path.relpath(os.path.join(dirpath, name), root).replace(os.sep, "/"))
    return sorted(out)


def http(url, method="GET", headers=None, timeout=60):
    req = urllib.request.Request(url, method=method, headers=dict({"User-Agent": UA}, **(headers or {})))
    try:
        resp = urllib.request.urlopen(req, timeout=timeout)
    except urllib.error.HTTPError as e:
        return e.code, e.headers, e.read()
    with resp:
        return resp.status, resp.headers, resp.read()


# ------------------------------------------------------------------ gate ----


def gate(tree, check_links):
    tree = os.path.abspath(tree)
    files = all_files(tree)
    problems = []
    if "_headers" not in files:
        problems.append("_headers missing")
    if "index.html" not in files or "404.html" not in files:
        problems.append("index.html or 404.html missing")
    if len(files) > MAX_FILES:
        problems.append("%d files > %d" % (len(files), MAX_FILES))
    total = 0
    links = set()
    for rel in files:
        size = os.path.getsize(os.path.join(tree, rel))
        total += size
        if "json" in rel.lower():
            problems.append("%s: JSON path (no JSON serving)" % rel)
        if size > MAX_FILE:
            problems.append("%s: %d bytes > 25 MiB" % (rel, size))
        if rel.endswith(".html"):
            text = open(os.path.join(tree, rel), encoding="utf-8").read()
            for host in LINK_HOSTS:
                links.update(re.findall(r'href="(https://%s/[^"]*)"' % re.escape(host), text))
    log("gate %s: %d files, %d bytes, largest %d bytes" % (
        tree, len(files), total, max(os.path.getsize(os.path.join(tree, f)) for f in files)))
    if check_links:
        if not links:
            log("  no download links in the HTML (Setup not published: pages show 即将开放下载)")
        for url in sorted(links):
            try:
                status, _h, _b = http(url, method="HEAD", timeout=30)
            except (urllib.error.URLError, socket.timeout, OSError) as e:
                status = "network error %s" % e
            log("  link %s -> %s" % (url, status))
            if status != 200:
                problems.append("dead download link %s (%s)" % (url, status))
    for p in problems:
        log("  GATE FAIL " + p)
    if problems:
        raise DeployError("gate failed (%d problems); nothing uploaded" % len(problems))
    log("  gate OK")
    return files


# ---------------------------------------------------------------- verify ----


def url_for(base, rel):
    """Pages serves dir/index.html at dir/ (and redirects the .html form)."""
    if rel == "index.html":
        path = ""
    elif rel.endswith("/index.html"):
        path = rel[: -len("index.html")]
    else:
        path = rel
    return base.rstrip("/") + "/" + urllib.parse.quote(path)


def verify(base, tree, attempts=10):
    tree = os.path.abspath(tree)
    files = [f for f in all_files(tree) if f not in ("_headers", "404.html")]
    failures = []
    for rel in files:
        local = open(os.path.join(tree, rel), "rb").read()
        ext = os.path.splitext(rel)[1]
        url = url_for(base, rel)
        last = None
        for i in range(attempts):
            try:
                status, h, body = http(url, headers={"Accept-Encoding": "gzip"}, timeout=120)
            except (urllib.error.URLError, socket.timeout, OSError) as e:
                status, h, body = None, {}, b""
                last = "network error %s" % e
            if status == 200:
                ctype = (h.get("Content-Type") or "").lower()
                if (h.get("Content-Encoding") or "").lower() == "gzip":
                    body = gzip.decompress(body)
                problems = []
                if "json" in ctype:
                    problems.append("JSON content type %r" % ctype)
                want = EXPECTED_TYPES.get(ext)
                if want and not ctype.startswith(want):
                    problems.append("Content-Type %r (want %s)" % (ctype, want))
                if hashlib.sha256(body).digest() != hashlib.sha256(local).digest():
                    problems.append("bytes differ (%d vs %d)" % (len(body), len(local)))
                last = "; ".join(problems) or None
                if last is None:
                    break
            elif status is not None:
                last = "HTTP %d" % status
            if i + 1 < attempts:
                time.sleep(min(5 * (i + 1), 30))
        log("  %-45s %s" % (url, last or "OK"))
        if last:
            failures.append("%s: %s" % (rel, last))

    # Custom 404 page for an unknown path.
    missing = base.rstrip("/") + "/no-such-page-" + secrets.token_hex(4) + "/"
    status, h, body = http(missing)
    ctype = (h.get("Content-Type") or "").lower()
    ok404 = status == 404 and ctype.startswith("text/html") and "页面不存在".encode() in body
    log("  %-45s HTTP %s %s %s" % (missing, status, ctype, "custom 404 OK" if ok404 else "WRONG"))
    if not ok404:
        failures.append("404 page: HTTP %s %s" % (status, ctype))

    # Security / cache headers from _headers.
    status, h, _b = http(base.rstrip("/") + "/")
    for name, want in (("Content-Security-Policy", "default-src 'self'"), ("X-Content-Type-Options", "nosniff")):
        have = h.get(name) or ""
        log("  header %s: %s" % (name, "OK" if want in have else "MISSING"))
        if want not in have:
            failures.append("header %s missing on /" % name)
    status, h, _b = http(base.rstrip("/") + "/assets/css/site.css", method="HEAD")
    cc = h.get("Cache-Control") or ""
    log("  /assets/ Cache-Control: %s" % cc)
    if "immutable" not in cc:
        failures.append("assets Cache-Control %r" % cc)
    status, h, body = http(base.rstrip("/") + "/media/xlqy-3.0-720p.mp4", headers={"Range": "bytes=0-99"})
    log("  video range request: HTTP %s, %d bytes, %s" % (status, len(body), h.get("Content-Type")))
    if status not in (200, 206) or not (h.get("Content-Type") or "").startswith("video/mp4"):
        failures.append("video: HTTP %s %s" % (status, h.get("Content-Type")))

    log("verify %s: %d files, %d failures" % (base, len(files), len(failures)))
    for f in failures:
        log("  FAIL " + f)
    return failures


# -------------------------------------------------------------- commands ----


def ensure_dns(cf, subdomain, domain, zone_name, project):
    zones = cf.call("look up zone", "GET", "/zones?name=" + urllib.parse.quote(zone_name)) or []
    if len(zones) != 1:
        raise DeployError("zone %s not found (or ambiguous) for this token" % zone_name)
    zone = zones[0]["id"]
    dp._SECRETS.append(zone)
    records = cf.call("list DNS records", "GET", "/zones/%s/dns_records?name=%s" % (zone, urllib.parse.quote(domain))) or []
    if records:
        r = records[0]
        if r.get("type") != "CNAME" or r.get("content") != subdomain:
            raise DeployError("DNS %s already exists as %s -> %s; refusing to change it" % (domain, r.get("type"), r.get("content")))
        log("  DNS CNAME %s -> %s exists (proxied=%s)" % (domain, subdomain, r.get("proxied")))
        return
    cf.call("create DNS CNAME", "POST", "/zones/%s/dns_records" % zone, {
        "type": "CNAME", "name": domain, "content": subdomain, "proxied": True, "ttl": 1,
        "comment": "XLQY website (Pages project %s)" % project,
    })
    log("  created DNS CNAME %s -> %s (proxied)" % (domain, subdomain))


def cmd_deploy(a):
    tree = os.path.abspath(a.tree)
    base = "https://" + a.domain
    log("[1/6] gate")
    gate(tree, check_links=True)
    token, account = dp.load_credentials(a.secrets_registry)
    cf = dp.Cloudflare(token, account)
    log("[2/6] token check")
    cf.call("verify account token", "GET", "/accounts/{a}/tokens/verify")
    log("[3/6] project")
    project = dp.ensure_project(cf, a.project, a.create_project)
    subdomain = project.get("subdomain") or a.project + ".pages.dev"
    log("[4/6] custom domain")
    attached = cf.call("get Pages domain", "GET", "/accounts/{a}/pages/projects/%s/domains/%s" % (a.project, a.domain), ok_missing=True)
    if attached is None:
        cf.call("attach Pages domain", "POST", "/accounts/{a}/pages/projects/%s/domains" % a.project, {"name": a.domain})
        log("  attached custom domain %s to %s" % (a.domain, a.project))
    else:
        log("  custom domain %s already attached (status %s)" % (a.domain, attached.get("status")))
    ensure_dns(cf, subdomain, a.domain, a.zone, a.project)
    log("[5/6] wrangler pages deploy")
    r = dp.wrangler_deploy(tree, a.project, token, account, a.wrangler_version, "xlqy-site " + a.label)
    log("  deployment %s; uploaded=%s already=%s; %.1fs" % (r["url"], r["uploaded"], r["already"], r["seconds"]))
    dp.wait_domain_active(cf, a.project, a.domain, a.domain_wait)
    log("[6/6] remote verify %s" % base)
    if verify(base, tree):
        raise DeployError("remote verify failed")
    log("DONE %s" % base)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("gate")
    s.add_argument("--tree", required=True)
    s.add_argument("--check-links", action="store_true")
    s.set_defaults(fn=lambda a: gate(a.tree, a.check_links))
    s = sub.add_parser("deploy")
    s.add_argument("--tree", required=True, help="built site (site/dist)")
    s.add_argument("--project", default="xlqy-site")
    s.add_argument("--domain", default=os.environ.get("XLQY_SITE_DOMAIN", "xlqy.example.com"))
    s.add_argument("--zone", default=os.environ.get("XLQY_DOMAIN_ZONE", "example.com"))
    s.add_argument("--create-project", action="store_true")
    s.add_argument("--label", default=time.strftime("%Y%m%dT%H%M%SZ", time.gmtime()))
    s.add_argument("--domain-wait", type=int, default=1800)
    s.add_argument("--wrangler-version", default=dp.WRANGLER_VERSION)
    s.add_argument("--secrets-registry", default=dp.DEFAULT_REGISTRY)
    s.set_defaults(fn=cmd_deploy)
    s = sub.add_parser("verify")
    s.add_argument("--base-url", default="https://" + os.environ.get("XLQY_SITE_DOMAIN", "xlqy.example.com"))
    s.add_argument("--tree", required=True)
    s.set_defaults(fn=lambda a: sys.exit(1 if verify(a.base_url, a.tree) else 0))
    a = p.parse_args()
    try:
        a.fn(a)
    except DeployError as e:
        log("ERROR: %s" % e)
        sys.exit(2)


if __name__ == "__main__":
    main()
