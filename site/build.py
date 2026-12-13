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
import json
import os
import re
import shutil
import sys
import tomllib
import urllib.parse
from pathlib import Path

SITE = Path(__file__).resolve().parent
REPO = SITE.parent
CHANGELOG = REPO / "docs" / "changelog.md"
MAIN_STORY_FILE = REPO / "data" / "tasks" / "main_story_e2e_catalogue.json"
QUEST_CATALOGUE_FILE = REPO / "data" / "quests" / "catalogue.json"
VIDEO = Path(os.environ.get("XLQY_SITE_VIDEO") or (REPO / "docs" / "media" / "xlqy-progress-ad-720p.mp4"))
VIDEO_OUT = "media/xlqy-progress-ad-720p.mp4"

# (slug, output dir relative to dist ("" = root), nav label, <title> part, description)
PAGES = [
    ("home", "", "首页", None, "免费的爱好者同人重制版：支持 macOS、Windows、Android 原生客户端与浏览器网页版，四端同服。"),
    ("download", "download", "下载", "下载", "下载桌面安装器、Android 原生客户端或直接在浏览器里玩；首次放行步骤、系统需求与常见问题。"),
    ("guide", "guide", "玩法攻略", "玩法攻略与新手指南", "核心循环、新手大礼包、等级飞升、每日委托与离线挂机、限时活动时间表、通天塔与灵兽谷/御风台副本、装备强化洗练镶嵌锻造与 PK 规则。"),
    ("quests", "quests", "任务图鉴", "任务与剧情图鉴", "主线剧情（第一章与第二章仙魔双线共 70 个任务）、飞升任务、八仙与全服 388 个任务速查。"),
    ("changelog", "changelog", "更新日志", "更新日志", "重制进展与每次更新的内容。"),
    ("gallery", "gallery", "游戏截图", "游戏截图", "实机游戏画面截图。"),
    ("about", "about", "关于", "关于", "项目说明、免责声明与联系方式。"),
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


# ---------------------------------------------------------- quest catalogue --

_MAIN_STORY_RAW_TYPES = {
    "第一章", "第二章", "【序篇】", "【牛刀小试】", "【十步一杀】", "【纵横天下】",
    "【跃马江湖】", "【月落西陲】", "【仙河饮马】", "【错落江湖－仙】",
    "【飞飞仙女－仙】", "【天外飞仙－仙】", "【错落江湖－魔】", "【魔界四将－魔】",
    "【潇湘五丑－魔】",
}

_QUEST_CATEGORY_ORDER = [
    ("main", "主线剧情", "第一章共同主线与第二章仙/魔双线剧情任务"),
    ("ascend", "飞升任务", "一飞至五飞及飞升相关试炼任务"),
    ("newbie", "新手任务", "初入杭州城与基础指引任务"),
    ("legend", "八仙与启缘", "八仙传说、启缘篇、璇玑图、七星寻宝等经典系列任务"),
    ("social", "结婚与情侣", "情侣结缘、结婚仪式与同心任务"),
    ("loop", "循环与商旅", "钟步庭/钟步修每日循环任务与商旅跑商任务"),
    ("level", "等级支线", "按等级阶段解锁的各地图支线任务"),
    ("special", "特殊与奇遇", "野外触发、地图奇遇与特殊收集任务"),
]


def _clean_text(text: str) -> str:
    text = re.sub(r"\s+", " ", (text or "").strip())
    return text


def _quest_summary(q: dict) -> tuple[list[str], str, str]:
    """Return (npc_names, short_task_text, reward_summary) from a catalogue quest."""
    npcs: list[str] = []
    seen_npc: set[str] = set()
    task_text = ""
    reward_parts: list[str] = []
    for st in q.get("steps") or []:
        for n in st.get("npc_names") or []:
            n = n.strip()
            if n and n not in seen_npc:
                seen_npc.add(n)
                npcs.append(n)
        if not task_text:
            t = _clean_text(st.get("task_text") or st.get("description") or "")
            if t:
                task_text = t
        rw = st.get("reward") or {}
        if not reward_parts and isinstance(rw, dict):
            if rw.get("exp"):
                reward_parts.append(f"经验 {rw['exp']:,}")
            if rw.get("gold"):
                reward_parts.append(f"仙币 {rw['gold']:,}")
            if rw.get("reputation"):
                reward_parts.append(f"声望 +{rw['reputation']}")
            for it in (rw.get("items") or [])[:3]:
                if isinstance(it, dict) and it.get("name"):
                    cnt = it.get("count", 1)
                    reward_parts.append(f"{it['name']}×{cnt}" if cnt and cnt > 1 else str(it["name"]))
                elif isinstance(it, str) and it.strip():
                    reward_parts.append(it.strip())
            if not reward_parts and rw.get("raw_text"):
                reward_parts.append(_clean_text(str(rw["raw_text"])))
    if len(task_text) > 120:
        task_text = task_text[:118] + "…"
    return npcs[:4], task_text, " · ".join(reward_parts)


def _classify_quest(q: dict, main_ids: set[str]) -> str:
    name = (q.get("name") or q.get("id") or "").strip()
    raw = (q.get("raw_type") or "").strip()
    if name in main_ids or raw in _MAIN_STORY_RAW_TYPES:
        return "main"
    if raw == "飞升任务":
        return "ascend"
    if raw == "新手任务":
        return "newbie"
    if (
        name.startswith("【八仙】")
        or name.startswith("【启缘篇】")
        or raw in {"【璇玑图】", "【七星寻宝】", "【智者侠义】", "【夕阳无限】", "【贞光明珠】", "【鬼海魔劫】", "【仙道降龙】"}
    ):
        return "legend"
    if raw in {"结婚任务", "情侣任务", "【佳偶天成】", "【两小无猜】", "【比翼双飞】"}:
        return "social"
    if raw in {"循环任务", "商旅任务"}:
        return "loop"
    if raw == "等级任务":
        return "level"
    return "special"


def quest_values() -> dict[str, str]:
    """Build static HTML fragments for the quests/ page from data/tasks + data/quests."""
    if not MAIN_STORY_FILE.is_file() or not QUEST_CATALOGUE_FILE.is_file():
        return {
            "quest_stats_html": "",
            "main_story_html": '<p class="muted">任务数据未生成。</p>',
            "quest_filter_bar_html": "",
            "quest_catalogue_html": "",
            "quest_total_count": "0",
            "main_story_count": "0",
        }

    ms = json.loads(MAIN_STORY_FILE.read_text(encoding="utf-8"))
    cat = json.loads(QUEST_CATALOGUE_FILE.read_text(encoding="utf-8"))
    quests_list = cat.get("quests") or []
    by_name: dict[str, dict] = {}
    for q in quests_list:
        qn = (q.get("name") or q.get("id") or "").strip()
        if qn and qn not in by_name:
            by_name[qn] = q

    ms_tasks = ms.get("tasks") or []
    main_ids = {(t.get("id") or "").strip() for t in ms_tasks if t.get("id")}

    # 1. Main story HTML grouped by lane (shared ch1, immortal ch2, demon ch2) and arc
    lane_specs = [
        ("shared", "第一章 · 共同主线", "tag-shared", "所有门派共通的开篇与成长主线，涵盖序篇至仙河饮马共 40 个剧情任务。"),
        ("immortal", "第二章 · 仙道主线", "tag-immortal", "一飞选择「仙」后开启的仙道剧情线（错落江湖－仙、飞飞仙女－仙、天外飞仙－仙）。"),
        ("demon", "第二章 · 魔道主线", "tag-demon", "一飞选择「魔」后开启的魔道剧情线（错落江湖－魔、魔界四将－魔、潇湘五丑－魔）。"),
    ]
    ms_blocks: list[str] = []
    for lane_key, lane_title, badge_cls, lane_desc in lane_specs:
        lane_tasks = [t for t in ms_tasks if t.get("lane") == lane_key]
        arcs: dict[str, list[dict]] = {}
        for t in lane_tasks:
            arc = (t.get("arc") or "主线").strip()
            arcs.setdefault(arc, []).append(t)
        arc_cards: list[str] = []
        for arc_name, arc_tasks in arcs.items():
            rows: list[str] = []
            for idx, t in enumerate(arc_tasks, 1):
                tid = (t.get("id") or "").strip()
                q_meta = by_name.get(tid) or {}
                npcs, summary, reward = _quest_summary(q_meta)
                if not npcs:
                    seen_s: set[str] = set()
                    for st in t.get("steps") or []:
                        for n in st.get("npc_names") or []:
                            n = n.strip()
                            if n and n not in seen_s:
                                seen_s.add(n)
                                npcs.append(n)
                    npcs = npcs[:4]
                npc_html = f'<span class="q-npc">NPC：{" / ".join(html.escape(n) for n in npcs)}</span>' if npcs else ""
                rw_html = f'<span class="q-rw">{html.escape(reward)}</span>' if reward else ""
                desc_html = f'<p class="q-desc">{html.escape(summary)}</p>' if summary else ""
                rows.append(
                    f'<li><div class="q-row-head"><span class="q-num">{idx:02d}</span>'
                    f'<b>{html.escape(tid)}</b>{npc_html}{rw_html}</div>{desc_html}</li>'
                )
            open_attr = " open" if lane_key == "shared" and arc_name in {"第一章", "【序篇】"} else ""
            arc_cards.append(
                f'<details class="card q-arc"{open_attr}>'
                f'<summary><span class="q-tag {badge_cls}">{html.escape(arc_name)}</span>'
                f'<span class="q-arc-count">{len(arc_tasks)} 个任务</span></summary>'
                f'<ol class="q-list">{"".join(rows)}</ol></details>'
            )
        ms_blocks.append(
            f'<div class="ms-lane">'
            f'<div class="ms-lane-head"><h3>{html.escape(lane_title)} <small>（{len(lane_tasks)} 个任务）</small></h3>'
            f'<p class="muted">{html.escape(lane_desc)}</p></div>'
            f'<div class="ms-arcs">{"".join(arc_cards)}</div></div>'
        )

    # 2. Full 388-quest categorized catalogue with static search/filter attributes
    grouped: dict[str, list[dict]] = {k: [] for k, _, _ in _QUEST_CATEGORY_ORDER}
    for q in quests_list:
        cat_key = _classify_quest(q, main_ids)
        grouped[cat_key].append(q)

    filter_btns = [
        f'<button type="button" class="q-tab is-active" data-qcat="all">全部（{len(quests_list)}）</button>'
    ]
    cat_sections: list[str] = []
    for cat_key, cat_label, cat_desc in _QUEST_CATEGORY_ORDER:
        items = grouped[cat_key]
        if not items:
            continue
        items.sort(key=lambda x: (x.get("raw_type") or "", (x.get("name") or x.get("id") or "").strip()))
        filter_btns.append(
            f'<button type="button" class="q-tab" data-qcat="{cat_key}">{html.escape(cat_label)}（{len(items)}）</button>'
        )
        rows = []
        for q in items:
            qname = (q.get("name") or q.get("id") or "").strip()
            raw = (q.get("raw_type") or "").strip()
            npcs, summary, reward = _quest_summary(q)
            search_blob = f"{qname} {raw} {' '.join(npcs)} {summary}".lower()
            npc_str = " / ".join(npcs) if npcs else "—"
            rows.append(
                f'<tr data-qitem="{html.escape(search_blob)}">'
                f'<th>{html.escape(qname)}'
                + (f' <span class="q-subtag">{html.escape(raw)}</span>' if raw and raw != cat_label else "")
                + f'</th>'
                f'<td>{html.escape(npc_str)}</td>'
                f'<td>{html.escape(summary or "游戏内按任务日志指引完成。")}</td>'
                f'<td>{html.escape(reward or "—")}</td>'
                f'</tr>'
            )
        open_attr = " open" if cat_key in {"ascend", "newbie", "loop"} else ""
        cat_sections.append(
            f'<details class="card q-group" data-qgroup="{cat_key}"{open_attr}>'
            f'<summary><b>{html.escape(cat_label)}</b><span class="q-arc-count">{len(items)} 个 · {html.escape(cat_desc)}</span></summary>'
            f'<div class="table-wrap"><table class="q-table">'
            f'<thead><tr><th>任务名称</th><th>相关 NPC</th><th>任务说明</th><th>主要奖励</th></tr></thead>'
            f'<tbody>{"".join(rows)}</tbody></table></div></details>'
        )

    stats_html = (
        '<ul class="stat-strip">'
        f'<li class="card"><b>{len(ms_tasks)}</b><span>主线剧情（第一章 40 · 仙道 15 · 魔道 15）</span></li>'
        f'<li class="card"><b>{len(quests_list)}</b><span>全服收录任务（含支线 / 奇遇 / 等级）</span></li>'
        f'<li class="card"><b>{len(grouped["ascend"])}</b><span>飞升试炼任务（一飞至五飞）</span></li>'
        f'<li class="card"><b>{len(grouped["loop"])}</b><span>日常循环与商旅任务</span></li>'
        '</ul>'
    )

    return {
        "quest_stats_html": stats_html,
        "main_story_html": "\n".join(ms_blocks),
        "quest_filter_bar_html": "".join(filter_btns),
        "quest_catalogue_html": "\n".join(cat_sections),
        "quest_total_count": str(len(quests_list)),
        "main_story_count": str(len(ms_tasks)),
    }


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
    phone = '<svg class="dl-ico" viewBox="0 0 24 24" aria-hidden="true"><rect x="6" y="2.5" width="12" height="19" rx="2.2" fill="none" stroke="currentColor" stroke-width="1.8"/><circle cx="12" cy="18.2" r="1" fill="currentColor"/></svg>'
    android_path = (d.get("android_path") or "").strip()
    android_size = d.get("android_size") or "原生客户端 APK"
    if published and android_path:
        android_url = d["base"].rstrip("/") + android_path
        dl_android = (
            f'<a class="dl-btn dl-android" data-os="android" href="{html.escape(android_url)}" download>'
            f'{phone}<span><b>Android（原生客户端）</b><small>{html.escape(d["version"])} · {html.escape(android_size)}</small></span></a>'
        )
    else:
        dl_android = (
            f'<a class="dl-btn dl-android" data-os="android" href="{{{{root}}}}download/#android">'
            f'{phone}<span><b>Android 原生客户端</b><small>Godot + Rust 原生版 · 群文件获取 APK</small></span></a>'
        )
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
        "dl_android_button": dl_android,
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
    qv = quest_values()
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
        **qv,
    }

    pages = PAGES + [("404", "", None, "页面不存在", "页面不存在。")]
    for slug, rel, _label, title, desc in pages:
        root = "../" * (rel.count("/") + 1) if rel else ""
        if slug == "404":
            root = "/"  # served for any missing path, so links must be absolute
        frag = (SITE / "pages" / f"{slug}.html").read_text(encoding="utf-8")
        values = {**common, "root": root, "news": latest_news(releases, root)}
        # download buttons embed {{root}} themselves
        values["dl_mac_button"] = render(dl["dl_mac_button"], {"root": root})
        values["dl_win_button"] = render(dl["dl_win_button"], {"root": root})
        values["dl_android_button"] = render(dl["dl_android_button"], {"root": root})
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
