"""The dashboard page: one self-contained HTML file (inline CSS and SVG).

Character and account names are typed by players, so every value goes
through `html.escape`. The page loads nothing from elsewhere and refreshes
itself every five minutes.
"""

from __future__ import annotations

import html
from datetime import date, datetime, timedelta, timezone

from . import activity as act
from .activity import DAY_MS, HOUR_MS, Event, Session
from .store import Character

PROFESSIONS = {"Buddhist": "武士", "Taoist": "道士", "Scholar": "法师"}
ASC_CLASSES = {"Mortal": "未转", "First": "一转", "Second": "二转", "Third": "三转", "Fourth": "四转", "Fifth": "五转"}
END_REASONS = {
    "save": "下线", "leave": "断开", "takeover": "被新登录顶替", "restart_save": "服务器重启",
    "trust_end": "离线保留到期", "server": "服务器重启", "switch": "换角色", "": "在线中",
}
STALE_MS = 20 * 60_000


def esc(value: object) -> str:
    return html.escape(str(value), quote=True)


def fmt_duration(ms: int) -> str:
    minutes = round(ms / 60_000)
    if ms > 0 and minutes == 0:
        return "<1 分"
    hours, minutes = divmod(minutes, 60)
    return f"{hours} 小时 {minutes} 分" if hours else f"{minutes} 分"


def fmt_time(ms: int | None, tz_hours: int, with_year: bool = False) -> str:
    if ms is None:
        return "—"
    moment = datetime.fromtimestamp(ms / 1000, timezone(timedelta(hours=tz_hours)))
    return moment.strftime("%Y-%m-%d %H:%M" if with_year else "%m-%d %H:%M")


def character_label(name: str, info: Character | None) -> str:
    if info is None:
        return esc(name)
    parts = [f"Lv{info.level}" if info.level is not None else "",
             PROFESSIONS.get(info.profession, info.profession), ASC_CLASSES.get(info.asc_class, info.asc_class)]
    detail = " ".join(p for p in parts if p)
    deleted = " · 已删" if info.deleted else ""
    return f"{esc(name)} <span class=dim>{esc(detail)}{deleted}</span>"


def render_page(events: list[Event], characters: list[Character], meta: dict[str, str],
                now_ms: int, tz_hours: int = 8, chart_days: int = 30) -> str:
    by_name: dict[str, Character] = {}
    for c in sorted(characters, key=lambda c: c.deleted, reverse=True):
        by_name[c.name] = c  # a live character wins over a deleted one of the same name
    accounts = act.infer_accounts(events, {c.name: c.account for c in by_name.values()})
    sessions = act.build_sessions(events, accounts)
    history_ms = events[0].ts_ms if events else now_ms
    today = act.local_day(now_ms, tz_hours)
    first_day = max(act.local_day(history_ms, tz_hours), today - timedelta(days=chart_days - 1))
    days = [first_day + timedelta(days=i) for i in range((today - first_day).days + 1)]
    figures = act.daily(sessions, days, tz_hours, now_ms)
    week = act.account_rows(sessions, now_ms, 7)
    online = [s for s in sessions if s.end_ms is None]
    new_week = {c for d in figures if d.day > today - timedelta(days=7) for c in d.new_characters}
    yesterday = figures[-2].accounts if len(figures) > 1 else set()
    live_characters = sum(1 for c in characters if not c.deleted)

    body = [
        _header(meta, now_ms, tz_hours, events),
        _tiles([
            ("现在在线", str(len(online)), ""),
            ("今天活跃账号", str(len(figures[-1].accounts)) if figures else "0", f"昨天 {len(yesterday)}"),
            ("7 天活跃账号", str(len(week)), ""),
            ("7 天新角色", str(len(new_week)), "有记录以来第一次进入游戏"),
            ("账号 / 角色", f"{meta.get('accounts_total', '—')} / {live_characters}", "存档里的总数"),
        ]),
        _online(online, by_name, now_ms, tz_hours),
        _section("每日活跃账号", _bars([(d.day, len(d.accounts), f"{len(d.accounts)} 个账号，最多同时 {d.peak} 人") for d in figures], "")),
        _section("每日游戏时长（小时）", _bars([(d.day, round(d.play_ms / HOUR_MS, 1), fmt_duration(d.play_ms)) for d in figures], "")),
        _section("同时在线（最近 48 小时）", _steps(sessions, now_ms - 2 * DAY_MS, now_ms, now_ms, tz_hours)),
        _section("账号（最近 7 天）", _account_table(week, sessions, by_name, now_ms, tz_hours)),
        _section("最近 48 小时的会话", _session_table(sessions, by_name, now_ms, tz_hours)),
        _section("被拒绝的登录（最近 7 天）", _refusal_table(events, days[-7:], tz_hours)),
        _footer(history_ms, tz_hours),
    ]
    return _PAGE.format(body="\n".join(body))


def _header(meta: dict[str, str], now_ms: int, tz_hours: int, events: list[Event]) -> str:
    ingest_ms = int(meta["ingest_ok_ms"]) if meta.get("ingest_ok_ms") else None
    snapshot_ms = int(meta["snapshot_ms"]) if meta.get("snapshot_ms") else None
    latest = events[-1].ts_ms if events else None
    lines = [
        f"<h1>仙侣奇缘2 · 玩家活跃</h1>",
        f"<p class=dim>页面生成 {esc(fmt_time(now_ms, tz_hours, True))}（UTC{tz_hours:+d}）· "
        f"日志取到 {esc(fmt_time(ingest_ms, tz_hours))} · 最新事件 {esc(fmt_time(latest, tz_hours))} · "
        f"存档快照 {esc(fmt_time(snapshot_ms, tz_hours))}</p>",
    ]
    if ingest_ms is None or now_ms - ingest_ms > STALE_MS:
        lines.append("<p class=warn>日志超过 20 分钟没有更新，下面的“在线”可能不准。</p>")
    if meta.get("last_error"):
        lines.append(f"<p class=warn>上次采集失败：{esc(meta['last_error'][:300])}</p>")
    return "<header>" + "".join(lines) + "</header>"


def _tiles(tiles: list[tuple[str, str, str]]) -> str:
    cells = "".join(
        f"<div class=tile><div class=label>{esc(label)}</div><div class=value>{esc(value)}</div>"
        f"<div class=dim>{esc(note)}</div></div>"
        for label, value, note in tiles
    )
    return f"<div class=tiles>{cells}</div>"


def _section(title: str, content: str) -> str:
    return f"<section><h2>{esc(title)}</h2>{content}</section>"


def _online(online: list[Session], by_name: dict[str, Character], now_ms: int, tz_hours: int) -> str:
    if not online:
        return _section("现在在线", "<p class=dim>没有人在线。</p>")
    rows = "".join(
        f"<tr><td>{character_label(s.character, by_name.get(s.character))}</td><td>{esc(s.account or '?')}</td>"
        f"<td>{esc(s.maps[-1])}</td><td>{esc(fmt_time(s.start_ms, tz_hours))}</td>"
        f"<td class=num>{esc(fmt_duration(now_ms - s.start_ms))}</td></tr>"
        for s in sorted(online, key=lambda s: s.start_ms)
    )
    return _section("现在在线", _table(["角色", "账号", "地图", "上线", "已在线"], rows))


def _account_table(rows: list[act.AccountRow], sessions: list[Session], by_name: dict[str, Character],
                   now_ms: int, tz_hours: int) -> str:
    if not rows:
        return "<p class=dim>最近 7 天没有人玩。</p>"
    body = "".join(
        f"<tr><td>{esc(r.account)}{' <span class=on>在线</span>' if r.online else ''}</td>"
        f"<td>{'<br>'.join(character_label(n, by_name.get(n)) for n in r.characters)}</td>"
        f"<td class=num>{esc(fmt_duration(r.play_24h_ms))}</td><td class=num>{esc(fmt_duration(r.play_7d_ms))}</td>"
        f"<td class=num>{r.sessions_7d}</td><td>{esc(fmt_time(r.last_seen_ms, tz_hours))}</td>"
        f"<td>{esc(fmt_time(r.first_seen_ms, tz_hours))}</td></tr>"
        for r in rows
    )
    return _table(["账号", "角色", "24 小时", "7 天", "次数", "最后在线", "首次记录"], body)


def _session_table(sessions: list[Session], by_name: dict[str, Character], now_ms: int, tz_hours: int) -> str:
    since = now_ms - 2 * DAY_MS
    recent = sorted((s for s in sessions if s.end_or(now_ms) > since), key=lambda s: -s.start_ms)[:300]
    if not recent:
        return "<p class=dim>没有会话。</p>"
    body = "".join(
        f"<tr><td>{character_label(s.character, by_name.get(s.character))}</td><td>{esc(s.account or '?')}</td>"
        f"<td>{esc(fmt_time(s.start_ms, tz_hours))}</td>"
        f"<td>{esc(fmt_time(s.end_ms, tz_hours)) if s.end_ms is not None else '<span class=on>在线</span>'}</td>"
        f"<td class=num>{esc(fmt_duration(s.end_or(now_ms) - s.start_ms))}</td>"
        f"<td>{esc(' → '.join(s.maps))}</td><td class=dim>{esc(END_REASONS.get(s.end_reason, s.end_reason))}</td></tr>"
        for s in recent
    )
    return _table(["角色", "账号", "开始", "结束", "时长", "地图", "结束方式"], body)


def _refusal_table(events: list[Event], days: list[date], tz_hours: int) -> str:
    per_day = act.refusals(events, days, tz_hours)
    reasons = sorted({r for counts in per_day.values() for r in counts})
    if not reasons:
        return "<p class=dim>没有。</p>"
    head = ["原因"] + [d.strftime("%m-%d") for d in days]
    body = "".join(
        f"<tr><td>{esc(reason)}</td>" + "".join(f"<td class=num>{per_day[d][reason] or ''}</td>" for d in days) + "</tr>"
        for reason in reasons
    )
    return _table(head, body)


def _table(head: list[str], body: str) -> str:
    cells = "".join(f"<th>{esc(h)}</th>" for h in head)
    return f"<div class=scroll><table><thead><tr>{cells}</tr></thead><tbody>{body}</tbody></table></div>"


def _bars(values: list[tuple[date, float, str]], unit: str) -> str:
    if not values:
        return "<p class=dim>还没有数据。</p>"
    width, height, pad = 720, 170, 22
    top = max(1.0, max(v for _, v, _ in values))
    slot = width / len(values)
    parts = []
    for i, (day, value, title) in enumerate(values):
        h = (height - 2 * pad) * value / top
        x, y = i * slot + slot * 0.15, height - pad - h
        parts.append(
            f"<rect class=bar x='{x:.1f}' y='{y:.1f}' width='{slot * 0.7:.1f}' height='{h:.1f}' rx='2'>"
            f"<title>{esc(day.strftime('%m-%d'))}：{esc(title)}</title></rect>"
        )
        if value:
            parts.append(f"<text class=val x='{x + slot * 0.35:.1f}' y='{y - 4:.1f}'>{esc(_num(value))}</text>")
        if len(values) <= 10 or i % max(1, len(values) // 10) == 0 or i == len(values) - 1:
            parts.append(f"<text class=tick x='{x + slot * 0.35:.1f}' y='{height - 6}'>{esc(day.strftime('%m-%d'))}</text>")
    return f"<svg viewBox='0 0 {width} {height}' role=img>{''.join(parts)}</svg>"


def _steps(sessions: list[Session], start_ms: int, end_ms: int, now_ms: int, tz_hours: int) -> str:
    points = act.concurrency(sessions, start_ms, end_ms, now_ms)
    width, height, pad = 720, 150, 22
    top = max(1, max(c for _, c in points))
    def x(ms: int) -> float:
        return (ms - start_ms) / (end_ms - start_ms) * width
    def y(count: int) -> float:
        return height - pad - (height - 2 * pad) * count / top
    path = [f"M0,{y(points[0][1]):.1f}"]
    for (at, count), (next_at, _) in zip(points, points[1:] + [(end_ms, 0)]):
        path.append(f"L{x(at):.1f},{y(count):.1f} L{x(next_at):.1f},{y(count):.1f}")
    ticks = []
    tz = timezone(timedelta(hours=tz_hours))
    first = datetime.fromtimestamp(start_ms / 1000, tz).replace(minute=0, second=0, microsecond=0)
    hour = first + timedelta(hours=(6 - first.hour % 6) % 6 or 6)
    while hour.timestamp() * 1000 < end_ms:
        hx = x(int(hour.timestamp() * 1000))
        ticks.append(f"<line class=grid x1='{hx:.1f}' x2='{hx:.1f}' y1='{pad}' y2='{height - pad}'/>"
                     f"<text class=tick x='{hx:.1f}' y='{height - 6}'>{esc(hour.strftime('%m-%d %H:%M' if hour.hour == 0 else '%H:%M'))}</text>")
        hour += timedelta(hours=6)
    peak, at = act.peak(sessions, start_ms, end_ms, now_ms)
    label = f"最多同时 {peak} 人" + (f"（{fmt_time(at, tz_hours)}）" if at else "")
    return (f"<svg viewBox='0 0 {width} {height}' role=img>{''.join(ticks)}"
            f"<text class=tick x='4' y='{pad - 6}' style='text-anchor:start'>{esc(label)}</text>"
            f"<path class=line d='{' '.join(path)}'/></svg>")


def _num(value: float) -> str:
    return str(int(value)) if float(value).is_integer() else f"{value:.1f}"


def _footer(history_ms: int, tz_hours: int) -> str:
    return (
        "<footer class=dim>"
        f"<p>时间都是 UTC{tz_hours:+d}（北京时间）。记录从 {esc(fmt_time(history_ms, tz_hours, True))} 开始。</p>"
        "<p>账号 = 一个玩家。会话从角色进入游戏算到下线、断开或被新登录顶替；服务器重启时算到旧进程最后一条记录。"
        "数据只读地取自游戏服务器日志和存档，不含密码。</p>"
        "</footer>"
    )


_PAGE = """<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="300">
<meta name="robots" content="noindex">
<title>玩家活跃</title>
<style>
:root {{ --bg:#f7f7f5; --card:#fff; --text:#1c1c1a; --dim:#6b6b66; --line:#e3e2dd; --accent:#3b6fd9; --on:#1f8a4c; --warn:#b5531c; }}
@media (prefers-color-scheme: dark) {{
  :root {{ --bg:#141413; --card:#1e1e1c; --text:#ecebe6; --dim:#9b9a94; --line:#33332f; --accent:#7aa2f7; --on:#4cc38a; --warn:#f0a36b; }}
}}
* {{ box-sizing:border-box; }}
body {{ margin:0; padding:16px; background:var(--bg); color:var(--text);
  font:14px/1.5 -apple-system, "PingFang SC", "Noto Sans CJK SC", "Microsoft YaHei", sans-serif; }}
main {{ max-width:1100px; margin:0 auto; }}
h1 {{ font-size:22px; margin:0 0 4px; }}
h2 {{ font-size:15px; margin:0 0 10px; }}
section, .tile {{ background:var(--card); border:1px solid var(--line); border-radius:10px; }}
section {{ padding:14px 16px; margin:14px 0; }}
.dim {{ color:var(--dim); }}
.warn {{ color:var(--warn); font-weight:600; }}
.on {{ color:var(--on); font-weight:600; }}
.tiles {{ display:grid; grid-template-columns:repeat(auto-fit, minmax(160px, 1fr)); gap:10px; margin:14px 0; }}
.tile {{ padding:12px 14px; }}
.tile .label {{ color:var(--dim); font-size:12px; }}
.tile .value {{ font-size:26px; font-weight:650; font-variant-numeric:tabular-nums; }}
.tile .dim {{ font-size:12px; }}
.scroll {{ overflow-x:auto; }}
table {{ border-collapse:collapse; width:100%; }}
th, td {{ text-align:left; padding:6px 8px; border-bottom:1px solid var(--line); vertical-align:top; white-space:nowrap; }}
th {{ color:var(--dim); font-weight:500; font-size:12px; }}
td.num {{ text-align:right; font-variant-numeric:tabular-nums; }}
svg {{ width:100%; height:auto; display:block; }}
svg .bar {{ fill:var(--accent); }}
svg .line {{ fill:none; stroke:var(--accent); stroke-width:2; }}
svg .grid {{ stroke:var(--line); }}
svg .val, svg .tick {{ fill:var(--dim); font-size:11px; text-anchor:middle; }}
footer {{ font-size:12px; margin:20px 0; }}
</style>
</head>
<body><main>
{body}
</main></body>
</html>
"""
