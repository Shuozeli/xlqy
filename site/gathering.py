"""Build-time resource index. Only the guide table reaches the browser."""
from __future__ import annotations

from collections import defaultdict
from html import escape
import json
from pathlib import Path


def rows(data: Path):
    def read(name):
        return json.loads((data / name).read_text(encoding="utf-8"))

    nodes = read("gathering/catalogue.json")
    peel = read("gathering/peeling.json")
    additions = read("gathering/herb_additions.json")
    policy = read("v3/map_policy.json")
    populations = read("monsters/populations.json")
    if any(source["schema_version"] != 1 for source in (nodes, peel, additions)) or policy["schema_version"] != 3 or populations["version"] != 1:
        raise ValueError("unsupported gathering guide data version")
    afk = {row["map_name"]: row["allow_afk"] for row in policy["maps"]}
    locations = defaultdict(dict)
    for row in populations["rows"]:
        if row["count"] <= 0:
            continue
        kind = "peel" if row["entity_kind"] == "Enemy" else {4: "dig", 5: "gather"}.get(row["source_action"])
        name = row["map_name"]
        locations[kind, row["name"]][name] = afk.get(name, policy["default_policy"]["allow_afk"])
    extra = defaultdict(list)
    for row in additions["additions"]:
        if row["value"] > 0:
            extra[row["table"]].append(row["item"])
    categories = {c["id"]: c for c in [*nodes["categories"], peel["category"]]}
    for kind, label in (("gather", "采集"), ("dig", "挖矿"), ("peel", "剥取")):
        for table in sorted(categories[kind]["tables"], key=lambda t: t["required_level"]):
            target = table["name"]
            places = locations[kind, target]
            items = [e["name"] for e in table["entries"] if not e["is_level"] and e["value"] > 0]
            if kind != "peel":
                items.extend(extra.pop(target, []))
            if not places or not items:
                raise ValueError(f"missing map or reward for {target}")
            yield label, target, table["required_level"], places, list(dict.fromkeys(items))
    if extra:
        raise ValueError(f"unknown gathering additions: {list(extra)}")


def render(data: Path) -> str:
    body = []
    for label, target, level, places, items in rows(data):
        maps = "、".join(escape(place) + ("" if auto else "<em>手动</em>") for place, auto in places.items())
        rewards = "、".join(escape(item) for item in items)
        body.append(
            f'<tr><td>{label} · {level} 级</td><td><strong>{escape(target)}</strong></td>'
            f'<td>{maps}</td><td>{rewards}</td></tr>'
        )
    return """<section class="harvest" aria-label="材料速查表">
<div class="harvest-tools" hidden>
  <div class="harvest-search">
    <input type="search" aria-label="搜材料、目标或地图" placeholder="搜材料、目标或地图" autocomplete="off">
    <select aria-label="操作类型"><option value="">全部类型</option><option>采集</option><option>挖矿</option><option>剥取</option></select>
    <button type="button" data-clear>重置</button>
  </div>
  <div class="harvest-examples">试试
    <button type="button">天麻</button><button type="button">钨金矿石</button>
    <button type="button">蛇胆</button><button type="button">太湖湖底</button>
  </div>
  <p role="status"></p>
</div>
<table><thead><tr><th>操作与等级</th><th>目标</th><th>地点</th><th>可能获得</th></tr></thead>
<tbody>""" + "\n".join(body) + """</tbody></table>
<button type="button" data-more hidden>展开全部</button>
</section>"""
