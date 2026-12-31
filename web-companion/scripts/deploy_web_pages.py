#!/usr/bin/env python3
"""Deploy a built web tree to Cloudflare Pages.

Two trees use it, both from the deploy host:

* the web companion (web-companion/dist), Pages project xlqy-web (the defaults);
* the full game client (tools/web_assets/build_web_client.sh), Pages project
  xlqy-pages-deploy:
  ``--project xlqy-pages-deploy --domain play.example.com --live-check all``
  (or ``new``), driven by tools/web_assets/deploy_web_client.sh.

Runs next to a copy of dist/deploy/xlqy_pages_deploy.py, whose Cloudflare
helpers it reuses: the credentials are read inside this process from the
secrets registry and are scrubbed from every printed line. Steps: token
check, ensure the Pages project (created only with --create-project), wrangler
upload to the project's production branch (Wrangler uploads only files whose
content hash the project does not have yet), attach the custom domain with a
proxied CNAME (never changes an existing different record), wait for the
domain, then live-check over HTTPS on the custom domain:

* ``index`` (default): the page answers with the uploaded index.html;
* ``all``: every file of the tree (bytes by SHA-256, no JSON content type,
  ``immutable`` on content-hashed files, ``no-cache`` on the page);
* ``new``: like ``all``, but only files new or changed since the last
  successful deploy from this directory (``--state``), plus the page, the
  fixed-URL files and the content index the page names.

What "fresh" means per file: the page is the only file whose URL cannot
change, so it must be ``no-cache``. Everything the page loads is
content-named (``-<hash>`` glue and WASM parts, packs, shards, and the
content index through the page's ``xlqy-content-index`` meta) and must be
``immutable``. The two fixed-URL files kept for older clients
(``assets/content-index.bin`` for the Electron shell, whose Node ``fetch``
has no HTTP cache, and the ``service-worker.js`` kill switch, which browsers
revalidate on every update check) are checked by bytes behind a random query
only: the zone's Browser Cache TTL can rewrite their
``Cache-Control`` to ``max-age=14400`` whatever ``_headers`` asks, and the
zone setting is deliberately left alone.

``--dry-run`` stops after the local checks, before any Cloudflare call.
"""
import argparse
import hashlib
import os
import re
import socket
import sys
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import xlqy_pages_deploy as pages  # noqa: E402

UA = {"User-Agent": "xlqy-web-deploy/1"}  # Cloudflare 403s the default urllib agent
# Must revalidate: the entry point, whose URL never changes.
NO_CACHE = ("index.html",)
# Fixed URLs kept for older clients; fetched with a random query, no
# Cache-Control requirement (the zone overrides it), never immutable.
FIXED_URL = ("assets/content-index.bin", "service-worker.js", "godot/main.pck")
MUTABLE = NO_CACHE + FIXED_URL
HASHED = re.compile(
    r"^(assets/packs/|assets/index/|snippets/|assets/content-index-[0-9a-f]{16}\.bin$|godot/main-[0-9a-f]{16}\.pck$)"
    r"|-[0-9a-f]{16}(_bg)?(\.part\d+-[0-9a-f]{16})?\.(js|wasm)$"
)
INDEX_META = re.compile(r'<meta name="xlqy-content-index" content="([^"]*)">')
GODOT_PCK_META = re.compile(r'<meta name="xlqy-godot-pck" content="([^"]*)">')


def page_index(tree):
    """`assets/<name>` of the content index the page names, or None."""
    page = os.path.join(tree, "index.html")
    if not os.path.isfile(page):
        return None
    with open(page, encoding="utf-8", errors="replace") as f:
        names = INDEX_META.findall(f.read())
    if not names:
        return None
    rel = "assets/" + names[0]
    if len(names) != 1 or not HASHED.search(rel) or not os.path.isfile(os.path.join(tree, rel)):
        raise pages.DeployError("index.html names a bad content index %r" % names)
    return rel


def page_godot_pck(tree):
    """`godot/main-<hash>.pck` named by `xlqy-godot-pck` in the page, or None."""
    page = os.path.join(tree, "index.html")
    if not os.path.isfile(page):
        return None
    with open(page, encoding="utf-8", errors="replace") as f:
        metas = GODOT_PCK_META.findall(f.read())
    if not metas:
        return None
    fields = metas[0].split()
    rel = fields[0] if fields else ""
    if len(metas) != 1 or len(fields) not in (3, 4) or not HASHED.search(rel) or not os.path.isfile(os.path.join(tree, rel)):
        raise pages.DeployError("index.html names a bad godot pck %r" % metas)
    return rel


def cache_problems(rel, cache):
    """What is wrong with the live Cache-Control of `rel` (a list)."""
    cache = cache.lower()
    if HASHED.search(rel):
        return [] if "immutable" in cache else ["Cache-Control %r (want immutable)" % cache]
    if rel in NO_CACHE:
        return [] if "no-cache" in cache else ["Cache-Control %r (want no-cache)" % cache]
    if rel in FIXED_URL and "immutable" in cache:
        return ["Cache-Control %r (fixed URL must not be immutable)" % cache]
    return []


def url_of(domain, rel):
    path = "" if rel == "index.html" else urllib.parse.quote(rel)
    url = "https://%s/%s" % (domain, path)
    if rel in MUTABLE:
        url += "?n=" + os.urandom(4).hex()
    return url


def check_live(domain, tree, rel, attempts=6):
    """None when the live file matches the tree, else the problem."""
    want = pages.file_sha256(os.path.join(tree, rel))
    last = None
    for attempt in range(attempts):
        try:
            status, headers, body = pages.http_get(url_of(domain, rel), dict(UA, **{"Accept-Encoding": "gzip"}), timeout=120)
        except (urllib.error.URLError, socket.timeout, OSError) as e:
            status, headers, body, last = None, {}, b"", "network error %s" % e
        if status == 200:
            data, encoding = pages.decoded(headers, body)
            problems = []
            ctype = (headers.get("Content-Type") or "").lower()
            if "json" in ctype:
                problems.append("Content-Type %s" % ctype)
            problems += cache_problems(rel, headers.get("Cache-Control") or "")
            if data is None or hashlib.sha256(data).hexdigest() != want:
                problems.append("bytes differ (encoding %s)" % encoding)
            if not problems:
                return None
            last = "; ".join(problems)
        elif status is not None:
            last = "HTTP %d" % status
        if attempt + 1 < attempts:
            pages.time.sleep(min(5 * (attempt + 1), 20))
    return "%s: %s" % (rel, last)


def live_check(domain, tree, files, workers=8):
    t0 = pages.time.time()
    with ThreadPoolExecutor(max_workers=workers) as pool:
        failures = [r for r in pool.map(lambda rel: check_live(domain, tree, rel), files) if r]
    pages.log("  live check https://%s/: %d files, %.1fs, %d failures" % (domain, len(files), pages.time.time() - t0, len(failures)))
    for failure in failures[:40]:
        pages.log("    FAIL " + failure)
    return failures


def files_to_check(mode, tree, previous):
    files = pages.tree_files(tree)
    if mode == "index":
        return ["index.html"]
    if mode == "all":
        return files
    current = {rel: pages.file_sha256(os.path.join(tree, rel)) for rel in files}
    named = page_index(tree)
    named_pck = page_godot_pck(tree)
    return sorted(
        rel for rel in files
        if rel in MUTABLE or rel in (named, named_pck) or previous.get(rel, (None,))[0] != current[rel]
    )


def local_checks(tree):
    files = pages.tree_files(tree)
    problems = [rel for rel in files if rel.lower().endswith((".json", ".map", ".webmanifest"))]
    problems += ["%s: %d bytes > 25 MiB" % (rel, os.path.getsize(os.path.join(tree, rel)))
                 for rel in files if os.path.getsize(os.path.join(tree, rel)) > 25 * 1024 * 1024]
    pages.check_built_pages(tree)  # raises on example.com / YOUR_... left in a page
    page_index(tree)  # raises on a page naming a missing/misnamed index
    page_godot_pck(tree)  # raises on a page naming a missing/misnamed godot pck
    if len(files) + 1 > 20000:
        problems.append("%d files > 20,000" % (len(files) + 1))
    if problems:
        raise pages.DeployError("tree rejected: " + "; ".join(problems[:20]))
    pages.log("  local checks: %d files (+ _headers), %d bytes" % (len(files), sum(os.path.getsize(os.path.join(tree, r)) for r in files)))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--tree", required=True, help="built tree (web-companion dist/ or build_web_client.sh output)")
    p.add_argument("--project", default="xlqy-web")
    p.add_argument("--domain", default=os.environ.get("XLQY_COMPANION_DOMAIN", "m.example.com"))
    p.add_argument("--zone", default=os.environ.get("XLQY_DOMAIN_ZONE", "example.com"))
    p.add_argument("--create-project", action="store_true")
    p.add_argument("--domain-wait", type=int, default=1800)
    p.add_argument("--wrangler-version", default=pages.WRANGLER_VERSION)
    p.add_argument("--secrets-registry", default=pages.DEFAULT_REGISTRY)
    p.add_argument("--label", default="xlqy web client")
    p.add_argument("--live-check", choices=["index", "all", "new"], default="index")
    p.add_argument("--state", help="deployed-files list for --live-check new (default <tree>/../deployed-files.txt)")
    p.add_argument("--dry-run", action="store_true", help="local checks only; no Cloudflare call")
    a = p.parse_args()
    tree = os.path.abspath(a.tree)
    if not os.path.isfile(os.path.join(tree, "index.html")):
        raise pages.DeployError("no index.html in %s" % tree)
    state = a.state or os.path.join(os.path.dirname(tree), "deployed-files.txt")
    previous = pages.read_list(state)
    pages.log("[0/6] local checks")
    local_checks(tree)
    check = files_to_check(a.live_check, tree, previous)
    pages.log("  live check plan: %s, %d files" % (a.live_check, len(check)))
    if a.dry_run:
        pages.log("DRY RUN: stopping before any Cloudflare call")
        return

    token, account = pages.load_credentials(a.secrets_registry)
    cf = pages.Cloudflare(token, account)
    pages.log("[1/6] token check")
    cf.call("verify account token", "GET", "/accounts/{a}/tokens/verify")
    pages.log("[2/6] project")
    project = pages.ensure_project(cf, a.project, a.create_project)
    branch = project.get("production_branch") or "main"
    pages.log("[3/6] upload to production branch %s" % branch)
    r = pages.wrangler_deploy(tree, a.project, token, account, a.wrangler_version, a.label, branch=branch)
    pages.log("  %s; uploaded=%s already=%s; %.1fs" % (r["url"], r["uploaded"], r["already"], r["seconds"]))
    pages.log("[4/6] custom domain")
    pages.ensure_domain(cf, a.project, project.get("subdomain") or a.project + ".pages.dev", a.domain, a.zone)
    pages.wait_domain_active(cf, a.project, a.domain, a.domain_wait)
    pages.log("[5/6] live check")
    if live_check(a.domain, tree, check):
        raise pages.DeployError("https://%s/ does not serve the uploaded tree yet" % a.domain)
    pages.log("[6/6] record deployed files -> %s" % state)
    pages.write_list(state, tree)
    pages.log("DONE https://%s/" % a.domain)


if __name__ == "__main__":
    try:
        main()
    except pages.DeployError as e:
        print("deploy failed: %s" % pages.redact(str(e)), file=sys.stderr)
        sys.exit(1)
