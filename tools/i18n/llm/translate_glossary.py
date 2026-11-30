#!/usr/bin/env python3
"""Translate the XLQY glossary (proper nouns + core terms) to English.

Pipeline (see docs/design/i18n-english.md section 3.6):
  1. read data/i18n/work/glossary/sources.json (build_glossary_sources.py)
  2. translate per category in batches through the configured Gemini endpoint
     (config.json / ~/.config/xlqy-ops/llm-config.json), validating every answer (ASCII only, no CJK, non-empty,
     unique within category); up to 3 attempts with the errors fed back
  3. consistency pass per category with the review model: fix inconsistent
     renderings of the same character/word, flag questionable entries
  4. write data/i18n/work/glossary/glossary.json (export_catalog.py writes data/i18n/en/glossary.json)

Every model answer is cached in SQLite keyed by
(source_hash, category, prompt_version, model), so reruns are free and an
interrupted run resumes. Entries already present in glossary.json with status
"locked" or "reviewed" are never overwritten.

Usage:
  uv run python tools/i18n/llm/translate_glossary.py [--only CAT,...] [--limit N]
         [--skip-review] [--dry-run]
"""
from __future__ import annotations

import argparse
import concurrent.futures as cf
import datetime as dt
import hashlib
import json
import os
import random
import re
import sqlite3
import sys
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
GLOSSARY_DIR = ROOT / "data" / "i18n" / "work" / "glossary"
SOURCES = GLOSSARY_DIR / "sources.json"
OUT_JSON = GLOSSARY_DIR / "glossary.json"
OUT_REVIEW = GLOSSARY_DIR / "review.md"
def _load_config() -> dict:
    cfg_path = Path(
        os.environ.get("XLQY_LLM_CONFIG", "")
        or str(Path.home() / ".config" / "xlqy-ops" / "llm-config.json")
    )
    if not cfg_path.is_file():
        cfg_path = HERE / "config.json"
    cfg = json.loads(cfg_path.read_text())
    if os.environ.get("XLQY_LLM_ENDPOINT"):
        cfg["endpoint"] = os.environ["XLQY_LLM_ENDPOINT"]
    if os.environ.get("XLQY_LLM_CALLER"):
        cfg["caller"] = os.environ["XLQY_LLM_CALLER"]
    return cfg


CONFIG = _load_config()

PROMPT_VERSION = "glossary-v1"
REVIEW_PROMPT_VERSION = "glossary-review-v1"
GLOSSARY_VERSION = 1

CJK = re.compile(r"[　-〿㐀-鿿＀-￯]")
ALLOWED = re.compile(r"^[A-Za-z0-9 '\-.,:!?&()/+]+$")
NAME_SOFT_MAX = 16
HARD_MAX = 40

CATEGORY_ORDER = [
    "core", "map", "task_series", "skill", "pet", "mount", "npc", "monster",
    "item", "item_quest", "task_title",
]

CATEGORY_GUIDE = {
    "core": "Core game-system vocabulary (professions, stats, elements, quality grades, currencies, systems, chat channels, quest types). These are UI words: use short, standard MMORPG English (e.g. HP, MP, Strength, Guild, Party). Keep quality ladders parallel.",
    "map": "Map and region names. Real Chinese places and named locations: pinyin place name + English feature word (杭州城 -> Hangzhou City, 太湖 -> Lake Tai, 七星洞 -> Seven Star Cave only when the name is descriptive rather than a real proper name). Floors/levels: '... 2F' style. Consistent feature words: 洞 Cave, 山 Mountain/Mount, 岭 Ridge, 林 Forest, 岛 Island, 谷 Valley, 殿 Hall, 宫 Palace, 城 City, 村 Village, 镇 Town, 塔 Tower, 寺 Temple, 关 Pass.",
    "task_series": "Quest series names that appear in brackets like 【八仙】. Translate the content only and keep the brackets as ASCII square brackets: 【八仙】 -> [Eight Immortals]. Keep series suffixes 仙/魔 consistent (－仙 -> ' - Immortal', －魔 -> ' - Demon').",
    "skill": "Skill names. Short, evocative English (2-3 words), meaning-based, fitting the school (Confucian ice/fire/lightning magic, Buddhist martial arts, Taoist summons/talismans). Avoid literal word salad.",
    "pet": "Pet names (creatures). Meaning-based creature names (e.g. Spirit Fox Cub). Keep variants of the same creature consistent.",
    "mount": "Mount names (rideable). Meaning-based, evocative, short.",
    "npc": "NPC names and titles. Personal names in pinyin with family name first (张三 -> Zhang San; 陈老汉 -> Old Man Chen; 赵大妈 -> Auntie Zhao). Titles/roles by meaning (新手指导员 -> Novice Guide, 五行山使者 -> Wuxing Mountain Envoy). Famous mythic/religious figures use their established English names (观音 -> Guanyin, 二郎神 -> Erlang Shen, 吕洞宾 -> Lu Dongbin, 孙悟空 -> Sun Wukong, 玉皇大帝 -> Jade Emperor). Unnamed people by role (小贩 -> Peddler).",
    "monster": "Monster / enemy names. Meaning-based creature names (妖 Demon/Fiend, 精 Spirit, 怪 Fiend, 鬼 Ghost, 魔 Demon, 兽 Beast). Named bosses that are personal names may keep pinyin. Keep series consistent (e.g. all 石头精 variants share 'Rock Spirit').",
    "item": "Item names (equipment, materials, consumables, gems, pet food, talismans). Meaning-based, concise, typical RPG item names. Equipment set pieces that share a prefix must share the English prefix. Do not add quality words that are not in the Chinese.",
    "item_quest": "Quest item names (key items needed for quests). Meaning-based, concise. Possessives like 田封的头 -> Tian Feng's Head (personal names in pinyin).",
    "task_title": "Quest titles (without the series bracket). Natural English quest titles, title case, concise. Personal names pinyin; idioms by meaning (一往情深 -> Deeply in Love).",
}

PROMPT = """You are localizing the Chinese wuxia/xianxia MMORPG "Xian Lv Qi Yuan II" (仙侣奇缘II) into English. You are building the terminology glossary that every later translation must follow.

Naming rules (fixed project decisions):
- People and places: Hanyu pinyin without tone marks, words separated per name convention (Zhang Sanfeng, Hangzhou). Family name first.
- Monsters, items, skills, pets, mounts, sects/schools, titles and roles: translate by meaning.
- Famous mythic, religious or historical figures: their established English name (Guanyin, Erlang Shen, Jade Emperor, Sun Wukong, Eight Immortals, Lu Dongbin, Nezha).
- Tone: classic wuxia/xianxia game English. Concise, evocative, never jokey or modern slang.
- The UI uses a 12px pixel font with 6px fixed-width ASCII cells: prefer names of at most 16 characters; never exceed 40.
- Output plain ASCII only: letters, digits, space and ' - . , : ! ? & ( ) / +. No accents or tone marks (Lu not Lü/Lv is fine), no curly quotes, no Chinese characters, no em dashes.
- Title Case for names. Be consistent: the same Chinese character or word with the same meaning gets the same English word across the batch and with the reference glossary.
- If the reference glossary below already translates a term that appears inside a name, reuse it.

Category: {category}
Category guide: {guide}

Reference glossary (already decided, reuse these):
{reference}

Translate each input term. Input is a JSON array of objects with "id", "zh" and "context" (where the term is used; the context may be Chinese).
Return ONLY a JSON array (no markdown, no prose) with one object per input id:
[{{"id": <same id>, "en": "<English>", "confidence": "high"|"medium"|"low", "note": "<optional, short, only if uncertain or ambiguous>"}}]

Input:
{payload}
"""

RETRY_SUFFIX = """
Your previous answer had these problems; fix them and return the full JSON array again:
{errors}
"""

REVIEW_PROMPT = """You are the terminology reviewer for the English localization of the Chinese wuxia/xianxia MMORPG "Xian Lv Qi Yuan II" (仙侣奇缘II).

Project naming rules: people and places in pinyin (no tone marks); monsters, items, skills, pets, mounts, titles by meaning; famous mythic figures by established English names (Guanyin, Erlang Shen, Jade Emperor). ASCII only. Prefer names of at most 16 characters (12px pixel UI). Title Case.

Below is the machine-translated glossary for category "{category}" ({guide}), followed by the locked core vocabulary for reference.

Find and fix:
1. Inconsistency: the same Chinese character or word (with the same meaning) translated differently across entries (e.g. 魔 as Demon in one and Devil in another, 精 as Spirit vs Sprite, set/series prefixes that differ).
2. Clear mistranslations, wrong romanization, wrong established names, or names that break the rules.
3. Two different Chinese terms that ended up with the same English (must be distinct unless the Chinese is effectively the same).
Do not churn: only change entries that are wrong or inconsistent. Prefer the majority rendering when fixing inconsistency.
Also flag (without necessarily changing) entries a human should double-check: ambiguous meaning, unknown proper names, culture-bound puns, or very long names.

Return ONLY JSON (no markdown):
{{"changes": [{{"zh": "...", "en": "<new English>", "reason": "<short>"}}],
  "flags": [{{"zh": "...", "reason": "<short>", "alternative": "<optional English alternative>"}}],
  "conventions": ["<short statement of a convention used in this category, e.g. 精 = Spirit>"]}}

Core vocabulary (reference):
{reference}

Entries ({count}), one per line as zh => en:
{payload}
"""


# --------------------------------------------------------------------------- io


class Stats:
    def __init__(self):
        self.lock = threading.Lock()
        self.calls = 0
        self.cached = 0
        self.transport_retries = 0
        self.rate_limited = 0
        self.garbage = 0
        self.seconds = 0.0

    def add(self, **kw):
        with self.lock:
            for k, v in kw.items():
                setattr(self, k, getattr(self, k) + v)


STATS = Stats()


class Cache:
    def __init__(self, path: str):
        p = Path(os.path.expanduser(path))
        p.parent.mkdir(parents=True, exist_ok=True)
        self.db = sqlite3.connect(str(p), check_same_thread=False)
        self.lock = threading.Lock()
        self.db.execute(
            "create table if not exists t (source_hash text, category text, prompt_version text, model text, value text, created text, primary key (source_hash, category, prompt_version, model))"
        )
        self.db.execute(
            "create table if not exists r (key text primary key, value text, created text)"
        )
        self.db.commit()

    def get(self, sh, cat, pv, model):
        with self.lock:
            row = self.db.execute(
                "select value from t where source_hash=? and category=? and prompt_version=? and model=?",
                (sh, cat, pv, model),
            ).fetchone()
        return json.loads(row[0]) if row else None

    def put(self, sh, cat, pv, model, value):
        with self.lock:
            self.db.execute(
                "insert or replace into t values (?,?,?,?,?,?)",
                (sh, cat, pv, model, json.dumps(value, ensure_ascii=False), now()),
            )
            self.db.commit()

    def rget(self, key):
        with self.lock:
            row = self.db.execute("select value from r where key=?", (key,)).fetchone()
        return json.loads(row[0]) if row else None

    def rput(self, key, value):
        with self.lock:
            self.db.execute(
                "insert or replace into r values (?,?,?)",
                (key, json.dumps(value, ensure_ascii=False), now()),
            )
            self.db.commit()


def now():
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def log(*a):
    print(time.strftime("%H:%M:%S"), *a, file=sys.stderr, flush=True)


class GarbageReply(Exception):
    pass


def call_gemini(model: str, text: str, retries: int | None = None) -> str:
    """One generateContent call through the proxy; returns the reply text.

    Retries transport errors, 429 and 5xx with exponential backoff. The
    caller id header is not logged.
    """
    url = CONFIG["endpoint"].format(model=model)
    body = json.dumps({
        "contents": [{"role": "user", "parts": [{"text": text}]}],
        "generationConfig": {"responseMimeType": "application/json", "temperature": 0.2},
    }).encode("utf-8")
    delay = 5.0
    last = None
    for attempt in range((CONFIG["transport_retries"] if retries is None else retries) + 1):
        req = urllib.request.Request(url, data=body, method="POST", headers={
            "content-type": "application/json",
            "x-api-key": CONFIG["caller"],
        })
        t0 = time.time()
        try:
            with urllib.request.urlopen(req, timeout=CONFIG["request_timeout_seconds"]) as r:
                data = json.loads(r.read().decode("utf-8"))
            STATS.add(calls=1, seconds=time.time() - t0)
            parts = data["candidates"][0]["content"]["parts"]
            out = "".join(p.get("text", "") for p in parts if not p.get("thought"))
            if "[" not in out and "{" not in out:
                STATS.add(garbage=1)
                raise GarbageReply(out[:120])
            return out
        except urllib.error.HTTPError as e:
            STATS.add(calls=1, seconds=time.time() - t0)
            last = f"HTTP {e.code}"
            if e.code == 429:
                STATS.add(rate_limited=1)
            if e.code not in (408, 429) and e.code < 500:
                raise
        except (urllib.error.URLError, TimeoutError, ConnectionError, KeyError, IndexError, json.JSONDecodeError, GarbageReply) as e:
            last = f"{type(e).__name__}: {str(e)[:120]}"
        STATS.add(transport_retries=1)
        sleep = delay * (1 + random.random())
        log(f"  retry {attempt + 1} after {last}; sleeping {sleep:.0f}s")
        time.sleep(sleep)
        delay = min(delay * 2, 120)
    raise RuntimeError(f"gemini call failed after retries: {last}")


def parse_json(text: str, opener: str):
    t = text.strip()
    t = re.sub(r"^```(?:json)?\s*|\s*```$", "", t)
    closer = "]" if opener == "[" else "}"
    i, j = t.find(opener), t.rfind(closer)
    if i < 0 or j < i:
        raise ValueError("no JSON found in reply")
    return json.loads(t[i : j + 1])


# ------------------------------------------------------------------ validation


def normalize_en(s: str) -> str:
    s = (s or "").strip()
    s = (s.replace("’", "'").replace("‘", "'").replace("“", '"')
         .replace("”", '"').replace("—", " - ").replace("–", "-")
         .replace("…", "...").replace("【", "[").replace("】", "]"))
    s = s.replace('"', "")
    import unicodedata
    s = unicodedata.normalize("NFKD", s)
    s = "".join(ch for ch in s if not unicodedata.combining(ch))
    return re.sub(r"\s+", " ", s).strip()


def validate_en(en: str, category: str) -> str | None:
    if not en:
        return "empty translation"
    if CJK.search(en):
        return "contains Chinese characters"
    allowed = ALLOWED if category != "task_series" else re.compile(r"^[A-Za-z0-9 '\-.,:!?&()/+\[\]]+$")
    if not allowed.match(en):
        bad = sorted({c for c in en if not allowed.match(c)})
        return f"non-allowed characters {bad!r}"
    if len(en) > HARD_MAX:
        return f"too long ({len(en)} > {HARD_MAX} chars)"
    return None


# ------------------------------------------------------------------ translate


def reference_for(batch, decided, core_ref):
    ref = dict(core_ref)
    for e in batch:
        for zh, en in decided.items():
            if len(zh) >= 2 and zh != e["zh"] and zh in e["zh"]:
                ref[zh] = en
    items = list(ref.items())[:220]
    return "\n".join(f"{zh} => {en}" for zh, en in items) or "(none yet)"


def translate_batch(batch, category, model, decided, core_ref, cache):
    """Returns {zh: {en, confidence, note, error?}} for the batch."""
    result = {}
    todo = []
    for e in batch:
        hit = cache.get(e["source_hash"], category, PROMPT_VERSION, model)
        if hit:
            result[e["zh"]] = hit
            STATS.add(cached=1)
        else:
            todo.append(e)
    errors_text = ""
    for attempt in range(CONFIG["validation_attempts"]):
        if not todo:
            break
        ids = {str(i): e for i, e in enumerate(todo)}
        payload = json.dumps(
            [{"id": i, "zh": e["zh"], "context": e["context"]} for i, e in ids.items()],
            ensure_ascii=False, indent=0,
        )
        prompt = PROMPT.format(
            category=category, guide=CATEGORY_GUIDE[category],
            reference=reference_for(todo, decided, core_ref), payload=payload,
        ) + (RETRY_SUFFIX.format(errors=errors_text) if errors_text else "")
        try:
            rows = parse_json(call_gemini(model, prompt), "[")
        except (ValueError, json.JSONDecodeError) as ex:
            errors_text = f"- the reply was not a valid JSON array ({ex})"
            continue
        errs = []
        got = {}
        for r in rows if isinstance(rows, list) else []:
            if not isinstance(r, dict):
                continue
            i = str(r.get("id"))
            if i not in ids:
                continue
            en = normalize_en(str(r.get("en", "")))
            err = validate_en(en, category)
            if err:
                errs.append(f"- id {i} ({ids[i]['zh']}): {err}: {en!r}")
                continue
            got[i] = {"en": en, "confidence": r.get("confidence", "medium"), "note": (r.get("note") or "")[:200]}
        for i, e in ids.items():
            if i in got:
                result[e["zh"]] = got[i]
                cache.put(e["source_hash"], category, PROMPT_VERSION, model, got[i])
            elif not any(x.startswith(f"- id {i} ") for x in errs):
                errs.append(f"- id {i} ({e['zh']}): missing from your answer")
        todo = [e for i, e in ids.items() if i not in got]
        errors_text = "\n".join(errs)
    for e in todo:
        result[e["zh"]] = {"en": "", "confidence": "low", "note": "", "error": errors_text[:300] or "no valid answer"}
    return result


def fix_collisions(entries, category, model, decided, core_ref, cache):
    """Re-ask terms whose English collides within the category."""
    by_en = {}
    for e in entries:
        if e.get("en"):
            by_en.setdefault(e["en"].lower(), []).append(e)
    clashes = [g for g in by_en.values() if len({x["zh"] for x in g}) > 1]
    if not clashes:
        return 0
    redo = []
    for g in clashes:
        redo.extend(g[1:])  # keep the first rendering, re-ask the others
    log(f"  {category}: {len(clashes)} collisions, re-asking {len(redo)} terms")

    def one(e):
        others = ", ".join(f"{x['zh']} => {x['en']}" for x in by_en[e["en"].lower()] if x is not e)
        e2 = dict(e)
        e2["context"] = (e["context"] + f" | MUST differ from: {others}")[:400]
        e2["source_hash"] = hashlib.sha256((e["source_hash"] + "|distinct|" + e["en"]).encode()).hexdigest()[:16]
        res = translate_batch([e2], category, model, decided, core_ref, cache)[e["zh"]]
        if res.get("en") and res["en"].lower() != e["en"].lower():
            e["en"] = res["en"]
            e["note"] = (e.get("note", "") + " (renamed to avoid clash)").strip()

    with cf.ThreadPoolExecutor(max_workers=CONFIG["concurrency"]) as ex:
        list(ex.map(one, redo))
    return len(redo)


# ---------------------------------------------------------------------- review


def review_part(category, part, ref, model, cache, label):
    """Review one chunk; on repeated failure split it in half (min 40)."""
    payload = "\n".join(f"{e['zh']} => {e['en']}" for e in part)
    key = hashlib.sha256("\0".join([REVIEW_PROMPT_VERSION, model, category, ref, payload]).encode()).hexdigest()
    hit = cache.rget(key)
    if hit is not None:
        STATS.add(cached=1)
        return [hit]
    prompt = REVIEW_PROMPT.format(category=category, guide=CATEGORY_GUIDE[category], reference=ref,
                                  count=len(part), payload=payload)
    attempts = CONFIG["validation_attempts"] if len(part) <= 40 else 1
    for _ in range(attempts):
        try:
            hit = parse_json(call_gemini(model, prompt, retries=2), "{")
            if isinstance(hit, dict):
                cache.rput(key, hit)
                return [hit]
        except (ValueError, json.JSONDecodeError, RuntimeError) as ex:
            log(f"  review {category} {label} ({len(part)}): {type(ex).__name__}: {str(ex)[:100]}")
    if len(part) <= 40:
        log(f"  review {category} {label}: no valid answer, skipped")
        return []
    half = len(part) // 2
    return (review_part(category, part[:half], ref, model, cache, label + "a")
            + review_part(category, part[half:], ref, model, cache, label + "b"))


def review_category(category, entries, core_ref, cache):
    model = CONFIG["models"]["review"]
    chunk = CONFIG["review_chunk"]
    out = {"changes": [], "flags": [], "conventions": []}
    ordered = sorted(entries, key=lambda e: e["zh"][-1:] + e["zh"])  # group by head char
    ref = "\n".join(f"{zh} => {en}" for zh, en in core_ref.items()) if category != "core" else "(this is the core list)"
    for k in range(0, len(ordered), chunk):
        for hit in review_part(category, ordered[k : k + chunk], ref, model, cache, f"chunk{k}"):
            for f in ("changes", "flags", "conventions"):
                v = hit.get(f) or []
                if isinstance(v, list):
                    out[f].extend(v)
    return out


# ------------------------------------------------------------------------ main


CATALOG = ROOT / "data" / "i18n" / "en" / "glossary.json"


def load_existing():
    """Earlier results plus human-reviewed/locked entries of the compiled
    catalog (data/i18n/en/glossary.json); the latter always win."""
    out = {}
    if OUT_JSON.exists():
        doc = json.loads(OUT_JSON.read_text())
        if doc.get("format") != "xlqy-i18n-glossary" or doc.get("version") != 1:
            raise SystemExit(f"{OUT_JSON}: unknown format/version, refusing to merge")
        out = {e["zh"]: e for e in doc["entries"]}
    if CATALOG.exists():
        cat = json.loads(CATALOG.read_text())
        if cat.get("schema_version") != 1 or cat.get("domain") != "glossary":
            raise SystemExit(f"{CATALOG}: unknown schema/domain")
        for e in cat["entries"]:
            if e.get("status") in ("reviewed", "locked"):
                zh = e["source"].strip()
                prev = out.get(zh, {})
                out[zh] = dict(prev, zh=zh, en=e["target"], status=e["status"],
                               note=e.get("note", ""), source_hash=prev.get("source_hash", ""))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default="")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--skip-review", action="store_true")
    args = ap.parse_args()

    src = json.loads(SOURCES.read_text())
    if src.get("format") != "xlqy-i18n-glossary-sources" or src.get("version") != 1:
        raise SystemExit("sources.json: unknown format/version")
    existing = load_existing()
    cache = Cache(CONFIG["cache_path"])
    bulk = CONFIG["models"]["bulk"]
    only = [c for c in args.only.split(",") if c]

    by_cat = {}
    for e in src["entries"]:
        by_cat.setdefault(e["category"], []).append(e)

    t_start = time.time()
    decided: dict[str, str] = {}
    core_ref: dict[str, str] = {}
    final: dict[str, dict] = {}
    reviews = {}

    for zh, e in existing.items():
        if e.get("status") in ("locked", "reviewed") and e.get("en"):
            decided[zh] = e["en"]

    for category in CATEGORY_ORDER:
        entries = by_cat.get(category, [])
        if only and category not in only:
            # keep earlier results for untouched categories
            for e in entries:
                if e["zh"] in existing:
                    final[e["zh"]] = existing[e["zh"]]
                    if existing[e["zh"]].get("en"):
                        decided[e["zh"]] = existing[e["zh"]]["en"]
                        if category == "core":
                            core_ref[e["zh"]] = existing[e["zh"]]["en"]
            continue
        if args.limit:
            entries = entries[: args.limit]
        log(f"{category}: {len(entries)} terms")
        # sort by context so similar kinds share a batch
        entries = sorted(entries, key=lambda e: (e["context"][:12], e["zh"]))
        size = CONFIG["batch_size"]
        batches = [entries[i : i + size] for i in range(0, len(entries), size)]
        results = {}
        with cf.ThreadPoolExecutor(max_workers=CONFIG["concurrency"]) as ex:
            futs = [ex.submit(translate_batch, b, category, bulk, dict(decided), core_ref, cache) for b in batches]
            for n, f in enumerate(cf.as_completed(futs), 1):
                results.update(f.result())
                log(f"  {category}: batch {n}/{len(batches)} done ({STATS.calls} calls)")
        rows = []
        for e in entries:
            prev = existing.get(e["zh"])
            if prev and prev.get("status") in ("locked", "reviewed"):
                rows.append(dict(prev, category=category, also=e["also"], source_hash=e["source_hash"], context=e["context"]))
                continue
            r = results[e["zh"]]
            rows.append({
                "zh": e["zh"], "en": r.get("en", ""), "category": category, "also": e["also"],
                "source_hash": e["source_hash"],
                "status": "machine" if r.get("en") and not r.get("error") else "flagged",
                "confidence": r.get("confidence", "medium"),
                "note": r.get("note", "") or "",
                "flag_reason": r.get("error", "") or "",
                "context": e["context"],
            })
        fix_collisions([r for r in rows if r["status"] != "locked"], category, bulk, decided, core_ref, cache)

        if not args.skip_review:
            rv = review_category(category, [r for r in rows if r.get("en")], core_ref, cache)
            reviews[category] = rv
            by_zh = {r["zh"]: r for r in rows}
            applied = 0
            for c in rv["changes"]:
                r = by_zh.get(str(c.get("zh", "")).strip())
                if not r or r.get("status") in ("locked", "reviewed"):
                    continue
                en = normalize_en(str(c.get("en", "")))
                if validate_en(en, category) or en == r["en"]:
                    continue
                r["machine_first"] = r["en"]
                r["en"] = en
                r["review_reason"] = str(c.get("reason", ""))[:200]
                applied += 1
            flagged = 0
            for fl in rv["flags"]:
                r = by_zh.get(str(fl.get("zh", "")).strip())
                if not r or r.get("status") in ("locked", "reviewed"):
                    continue
                r["status"] = "flagged"
                r["flag_reason"] = (r.get("flag_reason", "") + " " + str(fl.get("reason", ""))).strip()[:300]
                alt = normalize_en(str(fl.get("alternative", "") or ""))
                if alt and not validate_en(alt, category) and alt != r["en"]:
                    r["alternative"] = alt
                flagged += 1
            log(f"  {category}: review applied {applied} changes, {flagged} flags")
            # collisions introduced by the review are flagged, not re-asked
            seen = {}
            for r in rows:
                if r.get("en"):
                    k = r["en"].lower()
                    if k in seen and seen[k]["zh"] != r["zh"]:
                        r["status"] = "flagged"
                        r["flag_reason"] = (r.get("flag_reason", "") + f" same English as {seen[k]['zh']}").strip()
                    seen.setdefault(k, r)
        for r in rows:
            if r.get("en") and len(r["en"]) > NAME_SOFT_MAX and category != "task_title":
                r["long"] = True
            final[r["zh"]] = r
            if r.get("en"):
                decided[r["zh"]] = r["en"]
                if category == "core":
                    core_ref[r["zh"]] = r["en"]

    elapsed = time.time() - t_start
    entries = sorted(final.values(), key=lambda e: (CATEGORY_ORDER.index(e["category"]), e["zh"]))
    counts = {}
    for e in entries:
        c = counts.setdefault(e["category"], {"total": 0, "flagged": 0, "long": 0})
        c["total"] += 1
        c["flagged"] += e["status"] == "flagged"
        c["long"] += bool(e.get("long"))
    doc = {
        "format": "xlqy-i18n-glossary",
        "version": 1,
        "locale": "en",
        "glossary_version": GLOSSARY_VERSION,
        "prompt_version": PROMPT_VERSION,
        "review_prompt_version": REVIEW_PROMPT_VERSION,
        "models": CONFIG["models"],
        "date": now(),
        "source": "data/i18n/work/glossary/sources.json",
        "counts": counts,
        "entries": entries,
    }
    conventions = {}
    if OUT_JSON.exists():
        conventions = json.loads(OUT_JSON.read_text()).get("review_conventions", {})
    for k, v in reviews.items():
        conventions[k] = [str(x)[:200] for x in v["conventions"] if x]
    doc["review_conventions"] = conventions
    OUT_JSON.write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n")
    run = {"calls": STATS.calls, "cached": STATS.cached, "transport_retries": STATS.transport_retries,
           "rate_limited": STATS.rate_limited, "garbage_replies": STATS.garbage,
           "call_seconds": round(STATS.seconds), "wall_seconds": round(elapsed)}
    log("run stats", json.dumps(run))
    log("counts", json.dumps(counts, ensure_ascii=False))


if __name__ == "__main__":
    main()
