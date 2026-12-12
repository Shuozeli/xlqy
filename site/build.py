#!/usr/bin/env python3
"""Build the static game website into site/dist/.

    uv run python site/build.py            # build + guards
    uv run python site/build.py --out DIR  # build elsewhere

Standard library only (Python 3.11+ for tomllib). Every page is generated at
build time; the output never contains a .json file or a request to a third-party
host (repo rule: no JSON serving; Google Fonts/CDNs are unreachable in China).
"""
from __future__ import annotations

import argparse
import hashlib
import html
import os
import re
import shutil
import sys
import tomllib
import urllib.parse
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import guide_md  # noqa: E402  (stdlib-only Markdown renderer for docs/guide)

SITE = Path(__file__).resolve().parent
REPO = SITE.parent
CHANGELOG = REPO / "docs" / "changelog.md"
VIDEO = REPO / "docs" / "media" / "xlqy-progress-ad-720p.mp4"
VIDEO_OUT = "media/xlqy-progress-ad-720p.mp4"

# (slug, output dir relative to dist ("" = root), nav label, <title> part, description)
PAGES = [
    ("home", "", "首页", None, "免费的爱好者同人重制版：桌面客户端支持 macOS Apple 芯片与 Windows，也可以直接在浏览器里玩。"),
    ("download", "download", "下载", "下载", "下载小型安装器或直接在浏览器里玩；首次运行的放行步骤、系统需求与常见问题。"),
    ("changelog", "changelog", "更新日志", "更新日志", "重制进展与每次更新的内容。"),
    ("guide", "guide", "游戏指南", "游戏指南", "新手入门、主线与八仙任务、循环与日常、职业技能和锻造神器、宠物等玩法系统的完整说明。"),
    ("gallery", "gallery", "游戏截图", "游戏截图", "桌面客户端的实际游戏画面。"),
    ("about", "about", "关于", "关于", "项目说明、免责声明与联系方式。"),
]

# The 游戏指南 section is built from Markdown in docs/guide/ (the canonical source).
# (Markdown file, output dir, sub-nav label, description). The first entry is the
# section landing page and reuses the "guide" slot of PAGES.
GUIDE_DIR = REPO / "docs" / "guide"
GUIDE = [
    ("README.md", "guide", "总览", "游戏指南总览：从哪里看起、最常用的规则。"),
    ("newbie.md", "guide/newbie", "新手入门", "创建角色、新手大礼包、第一个任务、电脑版和手机版操作。"),
    ("quests-main.md", "guide/main-quests", "主线任务", "主线第一章与第二章仙线、魔线：每一步找谁、做什么、奖励和等级要求。"),
    ("quests-baxian.md", "guide/baxian", "八仙任务", "八仙元神任务链、飞升丹与飞升任务、启缘篇新手任务。"),
    ("quests-loop-daily.md", "guide/daily", "循环与日常", "循环任务、活动大使与每日活动、副本、等级任务和支线任务。"),
    ("classes-skills.md", "guide/classes", "职业与技能", "释家、儒家、道家的全部技能，技能升级与洗点，生活技能。"),
    ("systems.md", "guide/systems", "玩法系统", "锻造神器、强化、洗练、镶嵌、宠物、坐骑、传送、PK、邮箱等玩法系统。"),
]

# Base hosts a built page may always reference; hosts configured in site.toml
# (canonical_base, download.base, web.play_url, web.companion_url) are added dynamically.
ALLOWED_HOSTS = {"www.w3.org"}


def load_site_config() -> dict:
    override = os.environ.get("XLQY_SITE_CONFIG") or str(Path.home() / ".config" / "xlqy-ops" / "site.toml")
    cfg_path = Path(override) if Path(override).is_file() else (SITE / "site.toml")
    return tomllib.loads(cfg_path.read_text(encoding="utf-8"))


def allowed_hosts_for(cfg: dict) -> set[str]:
    hosts = set(ALLOWED_HOSTS)
    for url in (
        cfg.get("site", {}).get("canonical_base", ""),
        cfg.get("download", {}).get("base", ""),
        cfg.get("web", {}).get("play_url", ""),
        cfg.get("web", {}).get("companion_url", ""),
    ):
        netloc = urllib.parse.urlparse(url).hostname
        if netloc:
            hosts.add(netloc.lower())
    return hosts

HEADERS = """\
# Cloudflare Pages response headers for the game website (static HTML only).
/*
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  X-Frame-Options: SAMEORIGIN
  Content-Security-Policy: default-src 'self'; img-src 'self' data:; media-src 'self'; style-src 'self'; script-src 'self'; connect-src 'none'; object-src 'none'; base-uri 'self'; form-action 'none'; frame-ancestors 'self'
  Cache-Control: public, max-age=0, must-revalidate
/assets/*
  Cache-Control: public, max-age=31536000, immutable
/media/*
  Cache-Control: public, max-age=604800
  Content-Type: video/mp4
"""


# ---------------------------------------------------------------- markdown --

def inline(text: str) -> str:
    """Escape, then apply `code`, **bold** and [link](url)."""
    parts = re.split(r"(`[^`]+`)", text)
    out = []
    for part in parts:
        if part.startswith("`") and part.endswith("`") and len(part) > 1:
            out.append(f"<code>{html.escape(part[1:-1])}</code>")
            continue
        s = html.escape(part, quote=False)
        s = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", s)
        s = re.sub(
            r"\[([^\]]+)\]\((https?://[^)\s]+|[^)\s:]+)\)",
            lambda m: f'<a href="{html.escape(m.group(2))}">{m.group(1)}</a>',
            s,
        )
        out.append(s)
    return "".join(out)


UPCOMING = "即将推出"


def release_id(title: str, date: str | None) -> str:
    """Anchor id: `v<version>` when the title starts with one, else `v<date>`."""
    if date is None:
        return "upcoming"
    m = re.match(r"^(\d+\.\d+\.\d+)\b", title)
    return "v" + (m.group(1) if m else date)


def parse_changelog(text: str) -> list[dict]:
    """`## YYYY-MM-DD title` releases (or one `## 即将推出 title`), `### group`, `- item` lists, paragraphs."""
    releases: list[dict] = []
    cur = None
    para: list[str] = []
    in_list = False

    def flush_para():
        nonlocal para
        if para and cur is not None:
            cur["body"].append(f"<p>{inline(' '.join(para))}</p>")
        para = []

    def close_list():
        nonlocal in_list
        if in_list and cur is not None:
            cur["body"].append("</ul>")
        in_list = False

    for raw in text.splitlines():
        line = raw.rstrip()
        m = re.match(r"^## (\d{4}-\d{2}-\d{2}|" + UPCOMING + r")\s+(.*)$", line)
        if m:
            flush_para(); close_list()
            date = None if m.group(1) == UPCOMING else m.group(1)
            title = m.group(2).strip()
            cur = {"date": date, "title": title, "id": release_id(title, date), "body": []}
            releases.append(cur)
            continue
        if line.startswith("## "):
            raise SystemExit(f"changelog: release heading needs a date: {line!r}")
        if cur is None:  # preamble before the first release is not published
            continue
        if line.startswith("### "):
            flush_para(); close_list()
            cur["body"].append(f"<h3>{inline(line[4:].strip())}</h3>")
        elif re.match(r"^[-*] ", line):
            flush_para()
            if not in_list:
                cur["body"].append("<ul>")
                in_list = True
            cur["body"].append(f"<li>{inline(line[2:].strip())}</li>")
        elif line.startswith("  ") and in_list and line.strip():
            # continuation of the previous list item
            cur["body"][-1] = cur["body"][-1][:-5] + " " + inline(line.strip()) + "</li>"
        elif not line.strip():
            flush_para(); close_list()
        else:
            close_list()
            para.append(line.strip())
    flush_para(); close_list()
    if not any(r["date"] for r in releases):
        raise SystemExit("changelog: no dated releases found")
    ids = [r["id"] for r in releases]
    if len(set(ids)) != len(ids):
        raise SystemExit(f"changelog: duplicate release anchors {ids}")
    return releases


def changelog_html(releases: list[dict]) -> str:
    items = []
    for r in releases:
        rid = r["id"]
        when = (f'<time datetime="{r["date"]}">{r["date"]}</time>' if r["date"]
                else f'<span class="tag-upcoming">{UPCOMING}</span>')
        cls = "release card" + ("" if r["date"] else " is-upcoming")
        items.append(
            f'<article class="{cls}" id="{rid}">\n'
            f'<header>{when}'
            f'<h2><a href="#{rid}">{html.escape(r["title"])}</a></h2></header>\n'
            + "\n".join(r["body"])
            + "\n</article>"
        )
    return "\n".join(items)


def latest_news(releases: list[dict], root: str, limit: int = 3) -> str:
    r = next(x for x in releases if x["date"])  # newest published release
    lis = re.findall(r"<li>(.*?)</li>", "\n".join(r["body"]))[:limit]
    plain = [re.sub(r"<[^>]+>", "", x) for x in lis]
    short = [p if len(p) <= 64 else p[:62] + "…" for p in plain]
    rows = "\n".join(f"<li>{html.escape(s)}</li>" for s in short)
    return (
        f'<p class="news-date"><time datetime="{r["date"]}">{r["date"]}</time> · {html.escape(r["title"])}</p>\n'
        f'<ul class="news-list">\n{rows}\n</ul>\n'
        f'<p><a class="more" href="{root}changelog/#{r["id"]}">查看完整更新日志 →</a></p>'
    )


# ------------------------------------------------------------------- build --

def render(template: str, values: dict[str, str]) -> str:
    def sub(m):
        key = m.group(1)
        if key not in values:
            raise SystemExit(f"template: unknown placeholder {{{{{key}}}}}")
        return values[key]
    return re.sub(r"\{\{\s*([a-z_][a-z0-9_]*)\s*\}\}", sub, template)


def download_values(cfg: dict) -> dict[str, str]:
    d = cfg["download"]
    published = bool(d["published"])
    def button(os_key: str, label: str, icon: str) -> str:
        url = d["base"].rstrip("/") + d[f"{os_key}_path"]
        size = d[f"{os_key}_size"]
        if published:
            return (f'<a class="dl-btn dl-{os_key}" data-os="{os_key}" href="{html.escape(url)}" download>'
                    f'{icon}<span><b>{label}</b><small>{html.escape(d["version"])} · {html.escape(size)}</small></span></a>')
        return (f'<a class="dl-btn dl-{os_key} is-pending" data-os="{os_key}" href="{{{{root}}}}download/#status">'
                f'{icon}<span><b>{label}</b><small>即将开放下载</small></span></a>')
    apple = '<svg class="dl-ico" viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="4" width="18" height="12" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M1 19h22" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>'
    win = '<svg class="dl-ico" viewBox="0 0 24 24" aria-hidden="true"><path d="M3 5.5l7.5-1v7H3zM12 4.3L21 3v8.5h-9zM3 12.5h7.5v7L3 18.5zM12 12.5h9V21l-9-1.3z" fill="currentColor"/></svg>'
    status = (
        '<p class="status ok">安装器已发布。下载后按下面的步骤放行一次即可。</p>' if published else
        '<p class="status pending"><b>即将开放下载。</b>安装器正在做最后的测试，发布后这里的按钮会直接下载。'
        f'想第一时间知道，可以加玩家 QQ 群 {html.escape(cfg["site"]["qq_group"])}。</p>'
    )
    w = cfg["web"]
    globe = '<svg class="dl-ico" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M3 12h18M12 3c3 3.2 3 14.8 0 18M12 3c-3 3.2-3 14.8 0 18" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>'
    play = (f'<a class="dl-btn dl-play" href="{html.escape(w["play_url"])}" rel="noopener">'
            f'{globe}<span><b>在浏览器里玩</b><small>{html.escape(w["play_note"])}</small></span></a>')
    return {
        "play_button": play,
        "play_url": html.escape(w["play_url"]),
        "play_host": html.escape(w["play_url"].split("://", 1)[-1].rstrip("/")),
        "companion_url": html.escape(w["companion_url"]),
        "companion_host": html.escape(w["companion_url"].split("://", 1)[-1].rstrip("/")),
        "dl_mac_button": button("mac", "macOS（Apple 芯片）", apple),
        "dl_win_button": button("win", "Windows（64 位）", win),
        "dl_status": status,
        "dl_mac_size": html.escape(d["mac_size"]),
        "dl_win_size": html.escape(d["win_size"]),
        "dl_mac_app": html.escape(d["mac_app_name"]),
        "dl_host": html.escape(d["base"].split("://", 1)[-1].rstrip("/")),
    }


def nav_html(active: str, root: str) -> str:
    rows = []
    for slug, out, label, _t, _d in PAGES:
        href = root + (out + "/" if out else "")
        cur = ' aria-current="page"' if slug == active else ""
        rows.append(f'      <a href="{href}"{cur}>{label}</a>')
    return "\n".join(rows)


def guide_link(root: str):
    """Map a Markdown link target to a site URL (guide .md files -> their pages)."""
    pages = {md: rel for md, rel, _l, _d in GUIDE}

    def link(href: str) -> str:
        if re.match(r"^(https?:|mailto:|#)", href):
            return href
        path, _, frag = href.partition("#")
        if path not in pages:
            raise SystemExit(f"guide: link to unknown page {href!r}")
        return root + pages[path] + "/" + ("#" + frag if frag else "")
    return link


def guide_page(md: str, rel: str, root: str) -> tuple[str, str]:
    """Render one guide Markdown file into a page fragment; returns (title, html)."""
    doc = guide_md.render((GUIDE_DIR / md).read_text(encoding="utf-8"), guide_link(root))
    if not doc.title:
        raise SystemExit(f"guide: {md} needs a level-1 heading")
    tabs = []
    for g_md, g_rel, label, _d in GUIDE:
        cur = ' aria-current="page"' if g_rel == rel else ""
        tabs.append(f'<a href="{root}{g_rel}/"{cur}>{html.escape(label)}</a>')
    toc = ""
    h2 = [(hid, text) for level, hid, text in doc.headings if level == 2]
    if len(h2) >= 2:
        rows = "\n".join(f'<li><a href="#{hid}">{html.escape(text)}</a></li>' for hid, text in h2)
        toc = f'<nav class="guide-toc" aria-label="本页目录"><p>本页目录</p><ol>\n{rows}\n</ol></nav>\n'
    crumb = "" if rel == "guide" else f'<p class="crumb"><a href="{root}guide/">游戏指南</a> /</p>'
    frag = (
        f'<section class="page-head guide-head"><div class="wrap">{crumb}<h1>{html.escape(doc.title)}</h1></div></section>\n'
        f'<nav class="guide-nav" aria-label="游戏指南"><div class="wrap guide-nav-in">{"".join(tabs)}</div></nav>\n'
        f'<div class="wrap guide-layout{" has-toc" if toc else ""}">\n{toc}'
        f'<article class="guide-body">\n{doc.body}\n</article>\n</div>'
    )
    return doc.title, frag


def asset_version(static: Path) -> str:
    h = hashlib.sha256()
    for p in sorted(static.rglob("*")):
        if p.is_file() and p.suffix in {".css", ".js"}:
            h.update(p.read_bytes())
    return h.hexdigest()[:10]


def build(out: Path, cfg: dict | None = None) -> dict:
    if cfg is None:
        cfg = load_site_config()
    s = cfg["site"]
    releases = parse_changelog(CHANGELOG.read_text(encoding="utf-8"))
    base = (SITE / "templates" / "base.html").read_text(encoding="utf-8")

    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    shutil.copytree(SITE / "static", out / "assets")
    if VIDEO.exists():
        (out / "media").mkdir()
        shutil.copy2(VIDEO, out / VIDEO_OUT)
    else:
        print(f"warning: {VIDEO} missing; home page video will 404", file=sys.stderr)
    (out / "_headers").write_text(HEADERS, encoding="utf-8")
    (out / "robots.txt").write_text("User-agent: *\nAllow: /\n", encoding="utf-8")

    ver = asset_version(SITE / "static")
    dl = download_values(cfg)
    common = {
        "site_name": html.escape(s["name"]),
        "site_short": html.escape(s["short"]),
        "tagline": html.escape(s["tagline"]),
        "qq_group": html.escape(s["qq_group"]),
        "asset_version": ver,
        "video_src": VIDEO_OUT,
        "changelog": changelog_html(releases),
        "latest_date": next(r["date"] for r in releases if r["date"]),
        **dl,
    }

    pages = [p for p in PAGES if p[0] != "guide"] + [("404", "", None, "页面不存在", "页面不存在。")]
    pages += [("guide", rel, None, None, desc) for _md, rel, _l, desc in GUIDE]
    for slug, rel, _label, title, desc in pages:
        root = "../" * (rel.count("/") + 1) if rel else ""
        if slug == "404":
            root = "/"  # served for any missing path, so links must be absolute
        values = {**common, "root": root, "news": latest_news(releases, root)}
        # download buttons embed {{root}} themselves
        values["dl_mac_button"] = render(dl["dl_mac_button"], {"root": root})
        values["dl_win_button"] = render(dl["dl_win_button"], {"root": root})
        if slug == "guide":
            md = next(g[0] for g in GUIDE if g[1] == rel)
            doc_title, content = guide_page(md, rel, root)  # Markdown output is not a template
            title = "游戏指南" if rel == "guide" else f"{doc_title} · 游戏指南"
        else:
            frag = (SITE / "pages" / f"{slug}.html").read_text(encoding="utf-8")
            content = render(frag, values)
        canon = ""
        if s.get("canonical_base") and slug != "404":
            canon = f'<link rel="canonical" href="{html.escape(s["canonical_base"].rstrip("/"))}/{rel + "/" if rel else ""}">\n'
        page_title = s["name"] if title is None else f"{title} · {s['name']}"
        page = render(base, {
            **values,
            "page_title": html.escape(page_title),
            "description": html.escape(desc),
            "canonical": canon,
            "slug": slug,
            "nav": nav_html(slug, root),
            "content": content,
        })
        target = out / "404.html" if slug == "404" else out / rel / "index.html" if rel else out / "index.html"
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(page, encoding="utf-8")
    return cfg


# ------------------------------------------------------------------ guards --

def guard(out: Path, cfg: dict | None = None) -> list[str]:
    if cfg is None:
        cfg = load_site_config()
    allowed = allowed_hosts_for(cfg)
    problems = []
    url_re = re.compile(r"""(?:https?:)?//([a-z0-9.-]+\.[a-z]{2,})""", re.I)
    for p in sorted(out.rglob("*")):
        if not p.is_file():
            continue
        rel = p.relative_to(out).as_posix()
        if p.suffix.lower() == ".json" or "json" in p.name.lower():
            problems.append(f"{rel}: JSON file in site output (no JSON serving)")
        if p.suffix in {".html", ".css", ".js", ".svg", ""} or p.name == "_headers":
            text = p.read_text(encoding="utf-8", errors="replace")
            if re.search(r"application/json|\+json|\.json\b|JSON\.parse|fetch\(", text):
                problems.append(f"{rel}: references JSON or a runtime fetch")
            for host in url_re.findall(text):
                if host.lower() not in allowed:
                    problems.append(f"{rel}: external host {host}")
            if re.search(r"\{\{?[a-z_]+\}\}?", text) and p.suffix == ".html":
                problems.append(f"{rel}: unrendered placeholder")
    return problems


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", type=Path, default=SITE / "dist")
    args = ap.parse_args()
    cfg = build(args.out)
    problems = guard(args.out, cfg)
    for p in problems:
        print("GUARD:", p, file=sys.stderr)
    total = 0
    for p in sorted(args.out.rglob("*")):
        if p.is_file():
            total += p.stat().st_size
    pages = sorted(x.relative_to(args.out).as_posix() for x in args.out.rglob("*.html"))
    print(f"built {len(pages)} pages into {args.out} ({total / 1024 / 1024:.2f} MiB total)")
    for pg in pages:
        print(f"  {pg:28s} {(args.out / pg).stat().st_size / 1024:6.1f} KiB")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
