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

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gathering  # noqa: E402
import guide_md  # noqa: E402  (stdlib-only Markdown renderer for docs/guide)

SITE = Path(__file__).resolve().parent
REPO = SITE.parent
CHANGELOG = REPO / "docs" / "changelog.md"
MAIN_STORY_FILE = REPO / "data" / "tasks" / "main_story_e2e_catalogue.json"
# The game's own task texts. Not data/quests/catalogue.json: most of its names
# stand beside the text of another task.
QUEST_FILE = REPO / "data" / "tasks" / "task_presentation.json"
GAME_LINKS_FILE = REPO / "client" / "crates" / "core" / "src" / "guide_links" / "links.tsv"
OLD_PLAYER_GIFTS_FILE = REPO / "data" / "operations" / "old_player_gifts.json"
VIDEO = Path(os.environ.get("XLQY_SITE_VIDEO") or (REPO / "docs" / "media" / "xlqy-3.0-720p.mp4"))
VIDEO_OUT = "media/xlqy-3.0-720p.mp4"
# Not in the repository: made by tools/app_icon/make.py.
APP_ICON = REPO / "app-icon" / "out" / "web"

# (slug, output dir relative to dist ("" = root), nav label or None, <title> part, description)
PAGES = [
    ("home", "", "首页", None, "免费的爱好者同人重制版：支持 macOS、Windows、Android 原生客户端与浏览器网页版，四端同服。"),
    ("download", "download", "下载", "下载", "下载桌面安装器、群文件安装包、Android 客户端，或直接在浏览器里玩；首次放行步骤、系统需求与常见问题。"),
    ("account", "account", "注册", "注册账号", "注册仙侣奇缘 3.0 的游戏账号，免费。"),
    ("activities", "activities", "活动", "活动介绍", "每日活动时间表、签到和活跃度、通天塔、灵兽谷、御风台、世界首领、灵气潮汐和万兽仙坛。"),
    ("gift", "gift", "老玩家礼包", "2.0 老玩家礼包", "用 2.0 的账号和密码领取老玩家礼包码，在 3.0 里兑换。"),
    ("guide", "guide", "游戏指南", "游戏指南", "新手入门、主线与八仙任务、循环与日常、职业技能，以及强化、打宝、宠物等玩法系统的说明。"),
    ("quests", "quests", "任务图鉴", "任务与剧情图鉴", "主线剧情（第一章与第二章仙魔双线共 70 个任务）、飞升任务、八仙、支线与循环任务速查。"),
    ("changelog", "changelog", "更新日志", "更新日志", "重制进展与每次更新的内容。"),
    ("gallery", "gallery", "截图", "游戏截图", "实机游戏画面截图。"),
    ("about", "about", None, "关于", "项目说明、免责声明与联系方式。"),
]

# The 游戏指南 section is built from Markdown in docs/guide/ (the canonical source).
# (Markdown file, output dir, sub-nav label, description). The first entry is the
# section landing page and reuses the "guide" slot of PAGES.
GUIDE_DIR = REPO / "docs" / "guide"
GUIDE = [
    ("README.md", "guide", "总览", "游戏指南总览：从哪里看起、最常用的规则。"),
    ("newbie.md", "guide/newbie", "新手入门", "创建角色、新手大礼包、第一个任务、电脑版和手机版操作。"),
    ("install-from-file.md", "guide/install-from-file", "从文件安装", "网上下载太慢时，用群文件安装和更新电脑版：选哪个文件、怎么点、出现提示怎么办。"),
    ("quests-main.md", "guide/main-quests", "主线任务", "主线第一章与第二章仙线、魔线：每一步找谁、做什么、奖励和等级要求。"),
    ("quests-baxian.md", "guide/baxian", "八仙任务", "八仙元神任务链、飞升丹与飞升任务、启缘篇新手任务。"),
    ("quests-loop-daily.md", "guide/daily", "循环与日常", "循环任务、活动大使与每日活动、副本、等级任务和支线任务。"),
    ("classes-skills.md", "guide/classes", "职业与技能", "释家、儒家、道家的全部技能，技能升级与洗点，生活技能。"),
    ("systems.md", "guide/systems", "玩法系统", "强化、镶嵌、附魔、打宝和首领、宠物、坐骑、传送、PK、邮箱、摆摊等玩法系统。"),
    ("gathering.md", "guide/gathering", "采集、挖矿与剥取", "按材料、地图或怪物查询资源点、生活技能等级和仙侣助手的过滤名单。"),
    ("alchemy-materials.md", "guide/alchemy", "炼丹材料", "丹药、符和修器包的配方，每样材料在哪张图、哪一带，要几级技能。"),
]

# Base hosts a built page may always reference; hosts configured in site.toml
# (canonical_base, download.base, web.play_url, web.companion_url, web.account_api) are added dynamically.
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
        cfg.get("web", {}).get("account_api", ""),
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
  Content-Security-Policy: default-src 'self'; img-src 'self' data:; media-src 'self'; style-src 'self'; script-src 'self'; connect-src {connect}; object-src 'none'; base-uri 'self'; form-action 'none'; frame-ancestors 'self'
  Cache-Control: public, max-age=0, must-revalidate
/assets/*
  Cache-Control: public, max-age=31536000, immutable
/media/*
  Cache-Control: public, max-age=604800
  Content-Type: video/mp4
"""

# The only script that talks to a server: the account and gift forms.
FORMS_JS = "assets/js/forms.js"


def headers(cfg: dict) -> str:
    """The forms may reach the game server's account service and nothing else."""
    url = urllib.parse.urlparse(cfg["web"]["account_api"])
    return HEADERS.replace("{connect}", f"{url.scheme}://{url.netloc}")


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
    # Several entries on one day, or one version in several entries: the oldest keeps the plain
    # anchor (links to it stay right), newer ones get -2, -3.
    used: dict[str, int] = {}
    for release in reversed(releases):
        used[release["id"]] = count = used.get(release["id"], 0) + 1
        if count > 1:
            release["id"] = f'{release["id"]}-{count}'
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

_QUEST_CATEGORY_ORDER = [
    ("main", "主线剧情", "第一章共同主线与第二章仙/魔双线剧情任务"),
    ("ascend", "飞升任务", "一飞至五飞及飞升相关试炼任务"),
    ("newbie", "新手任务", "启缘篇：杭州城 1–10 级的任务"),
    ("legend", "八仙任务", "八仙元神任务链"),
    ("social", "结婚与情侣", "要和情侣两个人一起做，或结婚用"),
    ("loop", "循环与商旅", "钟步庭、钟步修的循环任务与跑商"),
    ("level", "等级支线", "按等级阶段解锁的各地图支线任务"),
    ("special", "特殊与奇遇", "跑环、周末活动、触发任务和原版的节日任务"),
]


def _clean_text(text: str) -> str:
    text = re.sub(r"<BR>", " ", text or "", flags=re.I)
    text = re.sub(r"</?color[^>]*>", "", text, flags=re.I).replace("仙币", "钱")
    return re.sub(r"\s+", " ", text).strip()


def _plain_reward(text: str) -> str:
    """A reward line of the task texts in the words of 3.0 (one money: 钱)."""
    text = re.sub(r"</?color[^>]*>", "", text or "", flags=re.I)
    parts = [_clean_text(x) for x in re.split(r"<BR>|，|,", text, flags=re.I)]
    parts = [re.sub(r"^(?:仙币|金钱)", "钱", x).replace(":", "：") for x in parts if x]
    return " · ".join(x for x in parts if not x.endswith("：无"))


def _guide_rows() -> dict[str, tuple[str, str]]:
    """{task: (who gives it, reward)} from the tables of the guide, which follow the scripts."""
    found: dict[str, tuple[str, str]] = {}
    for md in ("quests-main.md", "quests-loop-daily.md", "quests-baxian.md"):
        head: list[str] = []
        for line in (GUIDE_DIR / md).read_text(encoding="utf-8").splitlines():
            if not line.startswith("|"):
                head = []
                continue
            cells = [re.sub(r"\[([^\]]+)\]\([^)]*\)|\*\*", r"\1", c).strip() for c in line.strip().strip("|").split("|")]
            if not head:
                head = cells if cells[0] in {"步骤", "任务", "任务名"} else ["-"]
            elif len(cells) == len(head) and not cells[0].startswith("-"):
                row = dict(zip(head, cells))
                who = next((v for k, v in row.items() if k.startswith("找谁")), "")
                exp = next((v.split(" · ") for k, v in row.items() if k.startswith("经验：")), None)
                reward = f"经验 {exp[0]}–{exp[-1]}（按飞升阶段）、{row['钱']} 钱" if exp else row.get("奖励", "")
                if reward in {"—", "见任务说明"}:
                    reward = ""
                if who or reward:
                    found.setdefault(cells[0], (who, reward))
    return found


def _guide_unavailable() -> set[str]:
    """Tasks that the guide names as impossible to take at present."""
    text = (GUIDE_DIR / "quests-loop-daily.md").read_text(encoding="utf-8")
    names: set[str] = set()
    for title in ("### 找不到发任务的人的等级任务", "### 目前接不到的任务"):
        part = text.split(title, 1)[1].split("\n#", 1)[0].split("另外两个任务的情况不确定", 1)[0]
        for line in part.splitlines():
            if line.startswith("- "):
                names.update(re.split(r"[、（）()：:，。；\s*]+", line[2:].split("。")[0]))
    return {n for n in names if n}


def _quest_summary(q: dict, guide: dict[str, tuple[str, str]]) -> tuple[list[str], str, str]:
    """Return (npc_names, short_task_text, reward) of a task."""
    npcs: list[str] = []
    task_text = reward = ""
    for st in q.get("steps") or []:
        for n in st.get("npc_names") or []:
            if n.strip() and n.strip() not in npcs:
                npcs.append(n.strip())
        task_text = task_text or _clean_text(st.get("requirement_text"))
        reward = reward or _plain_reward(st.get("reward_text"))
    if not task_text:
        task_text = next((t for t in (_clean_text(st.get("description")) for st in q.get("steps") or []) if t), "")
    if len(task_text) > 120:
        task_text = task_text[:118] + "…"
    who, exact = guide.get((q.get("id") or "").strip().removeprefix("【启缘篇】"), ("", ""))
    if not npcs and who:
        npcs = [who]
    if re.match("完成(?:此|该)篇", reward):
        reward = "做完整篇才发奖励"
    return npcs[:4], task_text, exact or reward


def _classify_quest(q: dict, main_ids: set[str]) -> str:
    name = q["id"].strip()
    raw = (q.get("task_type") or "").strip()
    if name in main_ids:
        return "main"
    if raw in {"飞升任务", "【鬼海魔劫】", "【仙道降龙】"}:
        return "ascend"
    if name.startswith("【八仙】"):
        return "legend"
    if raw == "新手任务":
        return "newbie"
    if raw in {"结婚任务", "情侣任务", "【佳偶天成】", "【两小无猜】", "【比翼双飞】", "【七星寻宝】", "【夕阳无限】",
               "【璇玑图】", "【智者侠义】", "【贞光明珠】"}:
        return "social"
    if raw in {"循环任务", "商旅任务"}:
        return "loop"
    if raw == "等级任务":
        return "level"
    return "special"


def quest_values() -> dict[str, str]:
    """Build static HTML fragments for the quests/ page from data/tasks and the guide."""
    if not MAIN_STORY_FILE.is_file() or not QUEST_FILE.is_file():
        return {
            "quest_stats_html": "",
            "main_story_html": '<p class="muted">任务数据未生成。</p>',
            "quest_filter_bar_html": "",
            "quest_catalogue_html": "",
            "quest_total_count": "0",
            "main_story_count": "0",
        }

    ms = json.loads(MAIN_STORY_FILE.read_text(encoding="utf-8"))
    quests_list = json.loads(QUEST_FILE.read_text(encoding="utf-8"))["tasks"]
    guide_rows, unavailable = _guide_rows(), _guide_unavailable()
    by_name: dict[str, dict] = {}
    for q in quests_list:
        by_name[q["id"].strip()] = q

    ms_tasks = ms.get("tasks") or []
    main_ids = {(t.get("id") or "").strip() for t in ms_tasks if t.get("id")}

    # The order in which the tasks are really played is the one of the guide.
    played = {name: i for i, name in enumerate(guide_rows)}
    beside = {"捉万年草精": "捕捉草精", "捉娃娃鱼": "捕捉草精"}
    ms_tasks.sort(key=lambda t: played.get(beside.get(t["id"].strip(), t["id"].strip()), len(played)))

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
                npcs, summary, reward = _quest_summary(q_meta, guide_rows)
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

    # 2. Full categorized catalogue with static search/filter attributes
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
        items.sort(key=lambda x: (x.get("task_type") or "", x["id"].strip()))
        filter_btns.append(
            f'<button type="button" class="q-tab" data-qcat="{cat_key}">{html.escape(cat_label)}（{len(items)}）</button>'
        )
        rows = []
        for q in items:
            qname = q["id"].strip()
            raw = (q.get("task_type") or "").strip()
            npcs, summary, reward = _quest_summary(q, guide_rows)
            search_blob = f"{qname} {raw} {' '.join(npcs)} {summary}".lower()
            npc_str = " / ".join(npcs) if npcs else "—"
            rows.append(
                f'<tr data-qitem="{html.escape(search_blob)}">'
                f'<th>{html.escape(qname)}'
                + (f' <span class="q-subtag">{html.escape(raw)}</span>' if raw and raw != cat_label else "")
                + (' <span class="q-subtag">目前接不到</span>' if qname in unavailable else "")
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
        f'<li class="card"><b>{len(grouped["ascend"])}</b><span>飞升任务（一飞至五飞）</span></li>'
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
        "account_api": html.escape(w["account_api"].rstrip("/")),
        "dl_mac_button": button("mac", "macOS（Apple 芯片）", apple),
        "dl_win_button": button("win", "Windows（64 位）", win),
        "dl_android_button": dl_android,
        "dl_status": status,
        "dl_mac_size": html.escape(d["mac_size"]),
        "dl_win_size": html.escape(d["win_size"]),
        "dl_full_size": html.escape(d["win_full_size"]),
        "dl_content_size": html.escape(d["content_size"]),
        "dl_disk_size": html.escape(d["disk_size"]),
        "dl_android_size": html.escape(d["android_size"]),
        "dl_version": html.escape(d["version"]),
        "dl_mac_app": html.escape(d["mac_app_name"]),
        "dl_host": html.escape(d["base"].split("://", 1)[-1].rstrip("/")),
    }


def wan(amount: int) -> str:
    return f"{amount / 10_000:g} 万钱"


def gift_rows() -> str:
    """How the past in 2.0 becomes a gift, from the rules the server uses."""
    rules = json.loads(OLD_PLAYER_GIFTS_FILE.read_text(encoding="utf-8"))
    labels = {
        "online_hours": ("在线时间，全部角色加起来", "小时"),
        "tower_floor": ("通天塔到过的最高层", "层"),
        "enhance_stars": ("身上装备的强化星级（坐骑和宠物不算）", "星"),
        "pet_aptitude": ("宠物资质（带在身上最好的一只）", "级"),
        "saved_wan": (f"自己攒下的钱（每个角色先减去开局送的 {wan(rules['free_money_per_character'])}）", "万"),
    }
    if labels.keys() != rules["personal"].keys():
        raise SystemExit("gift page: old_player_gifts.json has other rules than the page explains")
    everyone = rules["everyone"]
    each = [wan(everyone["gold"])] + [f"{i['name']} ×{i['count']}" for i in everyone["items"]]
    rows = [("有礼包的人都有", "、".join(each), "")]
    for key, rule in rules["personal"].items():
        label, unit = labels[key]
        gives = [f"每 1 {unit} {wan(rule['gold_each'])}"] if "gold_each" in rule else []
        gives += [f"每 {i['every']} {unit} {i['name']} ×1" for i in rule.get("items", [])]
        rows.append((label, "；".join(gives), f"{rule['max']} {unit}"))
    return "\n".join("      <tr><th>{}</th><td>{}</td><td>{}</td></tr>".format(*map(html.escape, row)) for row in rows)


def nav_html(active: str, root: str) -> str:
    rows = []
    for slug, out, label, _t, _d in PAGES:
        if label is None:  # reached from the footer
            continue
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
    source = (GUIDE_DIR / md).read_text(encoding="utf-8")
    if md == "gathering.md":
        source = source.replace("<!-- gathering-index -->", "GATHERING_INDEX")
    doc = guide_md.render(source, guide_link(root))
    if not doc.title:
        raise SystemExit(f"guide: {md} needs a level-1 heading")
    if md == "gathering.md":
        marker = "<p>GATHERING_INDEX</p>"
        if doc.body.count(marker) != 1:
            raise ValueError("expected one gathering index marker")
        doc.body = doc.body.replace(marker, gathering.render(REPO / "data"))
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


def icon_links(out: Path, root: str) -> str:
    """The icon of the browser tab and of a phone's home screen."""
    if not (out / "assets" / "img" / "favicon-32.png").exists():
        return f'<link rel="icon" href="{root}assets/img/favicon.svg" type="image/svg+xml">\n'
    sizes = "".join(
        f'<link rel="icon" href="{icon_url(out, root, f"favicon-{size}")}" sizes="{size}x{size}" type="image/png">\n'
        for size in (16, 32, 192)
    )
    return f'{sizes}<link rel="apple-touch-icon" href="{icon_url(out, root, "apple-touch-icon")}">\n'


def icon_url(out: Path, root: str, name: str) -> str:
    """With a mark of its content: browsers keep everything in assets/ for a year."""
    data = (out / "assets" / "img" / f"{name}.png").read_bytes()
    return f"{root}assets/img/{name}.png?v={hashlib.sha256(data).hexdigest()[:10]}"


# The emblem in the header before the app icon, still there in developer builds.
OLD_MARK = (
    '<svg class="brand-mark" viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="18" fill="none"'
    ' stroke="currentColor" stroke-width="2"/><path d="M8 24c5-2 8-8 12-8s6 5 12 3" fill="none" stroke="currentColor"'
    ' stroke-width="2.4" stroke-linecap="round"/><circle cx="27" cy="13" r="3" fill="currentColor"/></svg>'
)


def brand_mark(out: Path, root: str) -> str:
    if not (out / "assets" / "img" / "logo.png").exists():
        return OLD_MARK
    return f'<img class="brand-mark" src="{icon_url(out, root, "logo")}" width="34" height="34" alt="">'


def sitemap(site_root: str) -> str:
    """Every page of the site for search engines."""
    paths = [p[1] for p in PAGES if p[0] != "guide"] + [g[1] for g in GUIDE]
    urls = "".join(f"<url><loc>{html.escape(site_root)}/{p + '/' if p else ''}</loc></url>\n" for p in paths)
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'
            f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{urls}</urlset>\n')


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
    if APP_ICON.is_dir():
        for icon in APP_ICON.glob("*.png"):
            shutil.copy2(icon, out / "assets" / "img" / icon.name)
        (out / "assets" / "img" / "favicon.svg").unlink()
    else:
        print(f"warning: {APP_ICON} missing; the old emblem stays", file=sys.stderr)
    if VIDEO.exists():
        (out / "media").mkdir()
        shutil.copy2(VIDEO, out / VIDEO_OUT)
    else:
        print(f"warning: {VIDEO} missing; home page video will 404", file=sys.stderr)
    (out / "_headers").write_text(headers(cfg), encoding="utf-8")
    site_root = (s.get("canonical_base") or "").rstrip("/")
    robots = "User-agent: *\nAllow: /\n"
    if site_root:
        robots += f"Sitemap: {site_root}/sitemap.xml\n"
        (out / "sitemap.xml").write_text(sitemap(site_root), encoding="utf-8")
    (out / "robots.txt").write_text(robots, encoding="utf-8")

    ver = asset_version(SITE / "static")
    dl = download_values(cfg)
    qv = quest_values()
    common = {
        "site_name": html.escape(s["name"]),
        "site_short": html.escape(s["short"]),
        "tagline": html.escape(s["tagline"]),
        "qq_group": html.escape(s["qq_group"]),
        "asset_version": ver,
        "gift_rows": gift_rows(),
        "video_src": VIDEO_OUT,
        "video_caption": html.escape(cfg["site"]["video_caption"]),
        "changelog": changelog_html(releases),
        "latest_date": next(r["date"] for r in releases if r["date"]),
        **dl,
        **qv,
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
        values["dl_android_button"] = render(dl["dl_android_button"], {"root": root})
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
        page_script = ""
        if slug in {"account", "gift"}:
            page_script = f'<script src="{root}{FORMS_JS}?v={ver}" defer></script>\n'
        elif rel == "guide/gathering":
            page_script = (f'<link rel="stylesheet" href="{root}assets/css/gathering.css?v={ver}">\n'
                           f'<script src="{root}assets/js/gathering.js?v={ver}" defer></script>\n')
        page = render(base, {
            **values,
            "page_title": html.escape(page_title),
            "description": html.escape(desc),
            "canonical": canon,
            "icon_links": icon_links(out, root),
            "brand_mark": brand_mark(out, root),
            "slug": slug,
            "page_script": page_script,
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
            pattern = r"application/json|\+json|\.json\b|JSON\.parse"
            if rel != FORMS_JS:
                pattern += r"|fetch\("
            if re.search(pattern, text):
                problems.append(f"{rel}: references JSON or a runtime fetch")
            for host in url_re.findall(text):
                if host.lower() not in allowed:
                    problems.append(f"{rel}: external host {host}")
            if re.search(r"\{\{?[a-z_]+\}\}?", text) and p.suffix == ".html":
                problems.append(f"{rel}: unrendered placeholder")
    return problems


def game_link_problems(out: Path, links: str | None = None) -> list[str]:
    """The game's windows link to guide pages and headings: each must be in the built site."""
    if links is None:
        links = GAME_LINKS_FILE.read_text(encoding="utf-8")
    rows = [line.split("\t") for line in links.splitlines() if line.strip() and not line.startswith("#")]
    problems = [] if rows else ["game links: the table is empty"]
    if not (out / "account" / "index.html").is_file():
        problems.append("game link: the site has no page account")
    for row in rows:
        topic, page, anchor = (row + ["", ""])[:3]
        built = out / "guide" / page / "index.html"
        if not built.is_file():
            problems.append(f"game link {topic}: the site has no page guide/{page}")
        elif anchor and f'id="{html.escape(anchor)}"' not in built.read_text(encoding="utf-8"):
            problems.append(f"game link {topic}: guide/{page} has no heading #{anchor}")
    return problems


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", type=Path, default=SITE / "dist")
    args = ap.parse_args()
    cfg = build(args.out)
    problems = guard(args.out, cfg) + game_link_problems(args.out)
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
