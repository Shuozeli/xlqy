#!/usr/bin/env python3
"""Translate any i18n domain (UI, server messages, descriptions, ...) to English.

Generalises the glossary pipeline (translate_glossary.py) to the unit
catalogs written by tools/i18n/inventory.py (docs/design/i18n-english.md
§3.6, Phase 1):

  1. read data/i18n/source/units.<domain>.json; units with the same source
     text are translated once
  2. batch by context (the file / module / window of the first `where`), with
     the code line around a literal so the model sees how it is used
  3. per batch: the glossary terms that occur in the batch sources (locked
     names), the domain style guide, the protected-token legend
  4. protect placeholders and tags ({}, {name}, ${x}, %s, <BR>, <color=..>)
     as ⟦n⟧, restore them afterwards; leading/trailing whitespace is kept
     mechanically
  5. validate every answer: token multiset parity, printable ASCII only,
     no CJK, non-empty, width budget (max_px / 6 px per ASCII cell) when the
     unit has one; glossary enforcement is a soft check (flagged). Failed
     units are re-asked with the errors, up to `validation_attempts` times
  6. review pass with the review model on a deterministic sample plus every
     flagged unit; valid fixes are applied (never to reviewed/locked entries)
  7. export data/i18n/en/<domain>.json in the compiler format
     (build_support/i18n_catalog.rs); reviewed/locked entries are never
     overwritten. Work data (flags, skips, review notes, run stats) goes to
     data/i18n/work/domains/<domain>.json

Every model answer is cached in SQLite keyed by
(sha(source+context), domain, prompt_version + glossary_version, model), so
reruns are free and an interrupted run resumes.

Usage:
  uv run python tools/i18n/llm/translate_domain.py --domain ui.client [--domain ...]
         [--limit N] [--skip-review] [--review-rate 0.1] [--budgets FILE]
"""
from __future__ import annotations

import argparse
import collections
import concurrent.futures as cf
import hashlib
import json
import re
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE.parent))

import translate_glossary as tg  # noqa: E402  (shared proxy client + cache)
from i18n_common import has_cjk, placeholders, sha256  # noqa: E402

ROOT = HERE.parents[2]
SOURCE_DIR = ROOT / "data" / "i18n" / "source"
EN_DIR = ROOT / "data" / "i18n" / "en"
WORK_DIR = ROOT / "data" / "i18n" / "work" / "domains"
CONFIG = tg.CONFIG

PROMPT_VERSION = "domain-v1"
REVIEW_PROMPT_VERSION = "domain-review-v2"
CELL_PX = 6  # song12 ASCII cell

DOMAINS = {
    "ui.client": (
        "Game client UI chrome of a 2D MMORPG rendered at 800x600 in a 12px pixel font where every ASCII "
        "character is a 6px cell: window titles, buttons, labels, tooltips, hints, settings, the auto-play "
        "assistant, chat channel names and short feedback/rejection messages. Be concise: buttons and labels "
        "1-3 words in Title Case, standard MMORPG wording (HP, MP, EXP, Party, Guild, Inventory, Equip, OK, "
        "Cancel). Keep hotkey markers like [T] or [ALT+1] exactly. Messages are short sentences ending with a period."
    ),
    "ui.web": (
        "Web companion app (React) of the MMORPG: the browser client with panels for character, bag, "
        "equipment, guild, welfare, auto-play assistant, login. Concise UI English, Title Case for buttons "
        "and headings, sentence case for hints and messages."
    ),
    "ui.launcher": (
        "Desktop launcher / installer (download, verify, update, start the game) and the Electron shell "
        "error dialogs. Plain, clear software English; sentence case for messages."
    ),
    "server.messages": (
        "Messages the game server sends to players: system chat notices, rejection reasons, reward and "
        "menu texts, guild/crafting/dungeon/ambassador/operations messages, status hints. Clear game "
        "English; sentences end with a period. Some strings are not shown to players (asset paths, script "
        "variable names, internal identifiers, audit logs): mark those skip."
    ),
    "items.description": (
        "Item descriptions shown in the item tooltip (equipment, consumables, materials, gift packs, quest "
        "items). Natural, concise tooltip English; keep numbers and level requirements exact; item, NPC and "
        "place names must use the glossary."
    ),
    "skills.description": (
        "Skill descriptions shown in the skill tooltip (Confucian elemental magic, Buddhist martial arts, "
        "Taoist summons and talismans, monster skills). One short evocative sentence or effect statement."
    ),
    "misc": (
        "Assorted data-declared display names and texts: equipment line names, gathering resources, flowers, "
        "crafting recipes, mounts, shops, tower/trial dungeon floors and bosses, achievements, daily "
        "commissions. Names in Title Case by meaning (people and places in pinyin); descriptions as "
        "sentences. Strings that are internal design notes may be marked skip."
    ),
    "tasks.text": (
        "Quest log texts: task requirements/objectives (what to do next), task descriptions (story "
        "background), reward texts (rewards list) and task types/chapters. Requirements are short imperative "
        "sentences (\"Go to Hangzhou and find Han Chuang.\"); descriptions are narrative wuxia prose; reward "
        "texts keep every number and the label: value layout (EXP: 1000). Coordinates like [30,143] stay as "
        "they are. Use the glossary for every NPC, monster, item and place name. Never translate a name twice "
        "differently."
    ),
    "dialogue": (
        "NPC conversations of a wuxia/xianxia story. The lines of one batch come from ONE NPC conversation "
        "script in script order (context.where names the script \\talk\\<map>\\<npc>.txt), so read the "
        "batch as a dialogue. context.speakers is who says the line: 主角 is the player character (young "
        "wandering swordsman/swordswoman, casual and bold), any other speaker is the NPC. Keep each NPC's voice "
        "consistent (an old monk stays formal, a child stays childish, a rogue stays rough) and natural, "
        "lightly archaic but readable English; no modern slang. Keep jokes and idioms by meaning. Numbered "
        "riddle/quiz answers keep their numbering. Use the glossary for every name. Lines are shown in a small "
        "dialogue box: do not pad, do not explain."
    ),
    "dialogue.choices": (
        "Player reply options in NPC conversations (the player character speaks). Short, natural first-person "
        "replies or menu options (\"I want to exchange Hero Cards\"). Keep any leading numbering like (1), 1、 "
        "or 1. as 1. / (1) in the same form. Quiz/riddle answers are translated literally; names via glossary."
    ),
    "script.messages": (
        "System messages produced by quest/event scripts: private notices to one player (rewards, "
        "insufficient items, quest state), map notices and world broadcasts (\"⟦0⟧ found the Ten-Thousand-"
        "Year Tree Demon's clone, everyone come help!\"). ⟦n⟧ tokens are filled at runtime with a player name, "
        "item, NPC, map name or number; Chinese quote marks 『』 around a token become nothing or plain "
        "quotes, keep the token where English grammar needs it. Sentences end with a period or exclamation "
        "mark. Use the glossary for every name."
    ),
    "script.choice_tables": (
        "Labels of script-built option tables (AddChoice columns: short item/NPC/reward names, prices, "
        "levels), table titles (ChoiceTitle) and input prompts (InputValue). Very short labels; leading "
        "spaces used for alignment are restored automatically. Names via glossary. Respect max_chars strictly."
    ),
}

# Domains whose units come from talk/task scripts: batches follow script order.
SCRIPT_DOMAINS = ("dialogue", "dialogue.choices", "script.messages", "script.choice_tables")

PROMPT = """You are localizing the Chinese wuxia/xianxia MMORPG "Xian Lv Qi Yuan II" (仙侣奇缘II) into English.

Domain: {domain}
{guide}

Rules:
- Output plain printable ASCII only (no accents, curly quotes, em dashes, ellipsis characters or Chinese). Use straight quotes "..." for 『』 or 「」 quoting, ... for ellipses, - for dashes.
- Tokens written as ⟦0⟧, ⟦1⟧, ... are placeholders or markup filled in at runtime (values, names, numbers, colour tags, line breaks). Every token of the source must appear exactly once in your English, unchanged; you may move them to fit English word order. Never add tokens.
- Use the glossary below for every name and game term it covers (exact spelling). People and places not in the glossary: pinyin, family name first; monsters, items, skills by meaning.
- Keep digits, hotkeys in brackets like [T] or [ALT+1], and ASCII punctuation such as : or / that structure a label.
- Keep the register of the source: a label stays a label, a sentence stays a sentence. Do not explain or add content.
- When an item gives "max_chars", the English must fit in that many characters (abbreviate sensibly).
- If a string is clearly not text a player reads (an asset path, an internal key, a log-only line), return "skip": true instead of a translation.

Glossary (locked names and terms that occur in this batch):
{glossary}

Input: a JSON array of objects with "id", "zh" (the source; ⟦n⟧ are tokens) and "context" (where it is used; "code" is the source line, which may be Chinese).
Return ONLY a JSON array (no markdown, no prose), one object per input id:
[{{"id": "<same id>", "en": "<English>", "skip": false, "note": "<optional, only if uncertain>"}}]

Input:
{payload}
"""

RETRY_SUFFIX = """
Your previous answer had these problems; fix them and return the JSON array again (only for the ids listed in the input):
{errors}
"""

REVIEW_PROMPT = """You are the senior reviewer of the English localization of the Chinese wuxia/xianxia MMORPG "Xian Lv Qi Yuan II" (仙侣奇缘II).

Domain: {domain}
{guide}

Check each machine translation against its Chinese source. Fix only real problems: mistranslation, wrong meaning, missed or invented content, broken or moved tokens (⟦n⟧ must each appear exactly once), a proper name that contradicts the glossary, clearly unidiomatic English, wrong register (a label must stay a short label), or text over "max_chars". Do not churn acceptable translations.
Never add or remove a final period by itself: labels, buttons, menu options, list entries, names and fragments have none; full sentences may keep theirs. The glossary lists names; do not force a glossary word onto ordinary vocabulary (需要 is "need", not a name). Plain printable ASCII only.

Glossary (locked):
{glossary}

Return ONLY a JSON array (no markdown) with one object per id you change or flag; omit ids that are fine:
[{{"id": "<id>", "en": "<corrected English, or empty when only flagging>", "reason": "<short>", "flag": false}}]
Set "flag": true (with or without a fix) when a human must check the entry (ambiguous source, unknown name, culture-bound pun).

Entries:
{payload}
"""

# ------------------------------------------------------------------ helpers

TOKEN_MARK = re.compile(r"⟦(\d+)⟧")
CODE_EXT = (".rs", ".ts", ".tsx", ".js", ".mjs", ".html")
ASSET = re.compile(r"\.(chr|img|wav|png|ogg|mp3|fbs|json|map|bmp|tga)\b", re.I)
_line_cache: dict[str, list[str]] = {}


def protect(text: str) -> tuple[str, list[str], str, str]:
    """(protected core, tokens, leading ws, trailing ws)."""
    lead = text[: len(text) - len(text.lstrip())]
    trail = text[len(text.rstrip()):]
    core = text.strip()
    toks = []
    out = []
    cursor = 0
    from i18n_common import TOKEN  # same regex as placeholders()
    for m in TOKEN.finditer(core):
        if m.group("escape"):
            continue
        out.append(core[cursor:m.start()])
        out.append(f"⟦{len(toks)}⟧")
        toks.append(m.group(0))
        cursor = m.end()
    out.append(core[cursor:])
    return "".join(out), toks, lead, trail


def restore(text: str, toks: list[str]) -> tuple[str, str | None]:
    seen = collections.Counter(int(m.group(1)) for m in TOKEN_MARK.finditer(text))
    for i in range(len(toks)):
        if seen.get(i, 0) != 1:
            return text, f"token ⟦{i}⟧ must appear exactly once (found {seen.get(i, 0)})"
    extra = [i for i in seen if i >= len(toks)]
    if extra:
        return text, f"unknown tokens {['⟦%d⟧' % i for i in extra]}"
    return TOKEN_MARK.sub(lambda m: toks[int(m.group(1))], text), None


def adjacent_captures(text: str) -> bool:
    from i18n_common import TOKEN
    spans = [(m.start(), m.end()) for m in TOKEN.finditer(text)
             if not m.group("escape") and not m.group("tag")]
    return any(a[1] == b[0] for a, b in zip(spans, spans[1:]))


def normalize(s: str) -> str:
    s = (s or "").replace("\r\n", "\n")
    s = (s.replace("’", "'").replace("‘", "'").replace("“", '"').replace("”", '"')
         .replace("—", " - ").replace("–", "-").replace("…", "...").replace("『", '"')
         .replace("』", '"').replace("【", "[").replace("】", "]").replace("：", ": ")
         .replace("，", ", ").replace("（", "(").replace("）", ")").replace(" ", " "))
    import unicodedata
    s = unicodedata.normalize("NFKD", s)
    s = "".join(ch for ch in s if not unicodedata.combining(ch))
    lines = [re.sub(r"[ \t]+", " ", line).strip() for line in s.split("\n")]
    return "\n".join(lines).strip()


def validate(unit, en_core: str, toks) -> tuple[str | None, str | None, str]:
    """(final target or None, error, warning)."""
    if not en_core:
        return None, "empty translation", ""
    restored, err = restore(en_core, toks)
    if err:
        return None, err, ""
    target = unit["lead"] + restored + unit["trail"]
    if has_cjk(target):
        return None, "contains Chinese characters", ""
    bad = sorted({c for c in target if not (c == "\n" or " " <= c <= "~")})
    if bad:
        return None, f"non-ASCII characters {bad!r}", ""
    if sorted(placeholders(target)) != sorted(placeholders(unit["source"])):
        return None, (f"placeholders differ: need {sorted(placeholders(unit['source']))}, "
                      f"got {sorted(placeholders(target))} (a stray % or {{ can form a token)"), ""
    if unit.get("max_px"):
        width = max(len(line) for line in restored.split("\n")) * CELL_PX
        if width > unit["max_px"]:
            return None, f"too wide: {width}px > {unit['max_px']}px (max_chars {unit['max_px'] // CELL_PX})", ""
    warn = ""
    missing = [en for zh, en in unit["terms"] if en.lower() not in target.lower()]
    if missing:
        warn = "glossary term not used: " + ", ".join(missing[:4])
    return target, None, warn


def code_line(where: str) -> str:
    m = re.match(r"^(.*?):(\d+)$", where)
    if not m or not m.group(1).endswith(CODE_EXT):
        return ""
    path, line = m.group(1), int(m.group(2))
    if path not in _line_cache:
        try:
            _line_cache[path] = (ROOT / path).read_text(encoding="utf-8").split("\n")
        except OSError:
            _line_cache[path] = []
    lines = _line_cache[path]
    if not 0 < line <= len(lines):
        return ""
    return re.sub(r"\s+", " ", lines[line - 1]).strip()[:200]


def context_group(unit) -> str:
    where = (unit["context"].get("where") or [unit["context"].get("domain", "")])[0]
    if where.startswith("data/dialogues/maps/"):
        # the kmscript export of a talk script: same conversation group
        where = "task_ir:talk\\" + where[len("data/dialogues/maps/"):].split("#")[0].replace("/", "\\")
        where = re.sub(r"\.json$", ".txt", where)
    where = re.sub(r":\d+$", "", where.split("#")[0])
    return where


_SCRIPT_ORDER: dict[tuple[str, str], int] | None = None


def script_order() -> dict[tuple[str, str], int]:
    """(task_ir script id, text) -> first instruction index, so a batch of a
    conversation reads in script order instead of sorted by text."""
    global _SCRIPT_ORDER
    if _SCRIPT_ORDER is None:
        order: dict[tuple[str, str], int] = {}
        import sys as _sys
        _sys.path.insert(0, str(ROOT / "tools"))
        import script_ir  # noqa: E402
        doc = script_ir.load_scripts(ROOT / "data" / "tasks" / "scripts.fbs")
        for which in ("client_scripts", "server_scripts"):
            for script in doc[which]:
                sid = script.get("id", "")
                for n, op in enumerate(script["instructions"]):
                    texts = []
                    if op["op"] == "dialogue":
                        texts.append(op.get("text", ""))
                    elif op["op"] == "choice_prompt":
                        texts.extend(c.get("label", "") for c in op.get("choices", []))
                    elif op["op"] == "host_call":
                        texts.extend(a["value"] for a in op.get("arguments", []) if a.get("kind") == "string")
                    for t in texts:
                        order.setdefault((sid, t), n)
        _SCRIPT_ORDER = order
    return _SCRIPT_ORDER


def main_story_scope() -> tuple[set[str], set[str]]:
    """(script groups, task-text sources) of the main story
    (data/tasks/main_story_e2e_catalogue.json): its NPC talk scripts, its
    task scripts and every text of its task presentation entries."""
    cat = json.loads((ROOT / "data" / "tasks" / "main_story_e2e_catalogue.json").read_text())
    if cat.get("schema_version") != 1:
        raise SystemExit("main_story_e2e_catalogue.json: unknown schema_version")
    ids = {t["id"] for t in cat["tasks"]}
    groups: set[str] = set()

    def add_script(path: str):
        path = path.replace("/", "\\").lstrip("\\")
        if not path:
            return
        head, _, rest = path.partition("\\")
        groups.add("task_ir:" + head.lower() + "\\" + rest)

    def walk(v):
        if isinstance(v, dict):
            for k, x in v.items():
                if k == "dialogue_source" and isinstance(x, str) and x.startswith("data/dialogues/maps/"):
                    add_script("talk/" + x[len("data/dialogues/maps/"):].replace(".json", ".txt"))
                elif k == "target_script" and isinstance(x, str):
                    add_script(x)
                else:
                    walk(x)
        elif isinstance(v, list):
            for x in v:
                walk(x)
    walk(cat["tasks"])
    pres = json.loads((ROOT / "data" / "tasks" / "task_presentation.json").read_text())
    texts: set[str] = set()

    def strings(v):
        if isinstance(v, str):
            texts.add(v)
        elif isinstance(v, dict):
            for x in v.values():
                strings(x)
        elif isinstance(v, list):
            for x in v:
                strings(x)
    for t in pres["tasks"]:
        if t.get("id") in ids:
            strings(t.get("steps", []))
            if t.get("virtual_path"):
                add_script(t["virtual_path"])
    return groups, texts


def in_main_story(unit, scope) -> bool:
    groups, texts = scope
    if unit["source"] in texts:
        return True
    for where in unit["context"].get("where") or []:
        g = context_group({"context": {"where": [where]}})
        if g in groups:
            return True
    return False


# ---------------------------------------------------------------- glossary


GENERIC_TERM_LIMIT = 12  # a 2-character name found in more sources than this is ordinary vocabulary


def load_glossary():
    """Locked names (data/i18n/en/glossary.json) plus the core vocabulary of
    the glossary work file (stats, currencies, systems), longest first."""
    doc = json.loads((EN_DIR / "glossary.json").read_text())
    if doc.get("schema_version") != 1 or doc.get("domain") != "glossary":
        raise SystemExit("glossary.json: unknown schema/domain")
    terms = {}
    core = set()
    work = ROOT / "data" / "i18n" / "work" / "glossary" / "glossary.json"
    if work.exists():
        wdoc = json.loads(work.read_text())
        if wdoc.get("format") != "xlqy-i18n-glossary" or wdoc.get("version") != 1:
            raise SystemExit(f"{work}: unknown format/version")
        for e in wdoc["entries"]:
            if e.get("category") == "core" and e.get("en"):
                terms[e["zh"]] = e["en"]
                core.add(e["zh"])
    for e in doc["entries"]:
        zh = e["source"].strip()
        if len(zh) >= 2 and e.get("target"):
            if e.get("status") in ("reviewed", "locked"):
                terms[zh] = e["target"]
            else:
                terms.setdefault(zh, e["target"])
    # 2-character names that are everyday words in the sources (需要, 任务
    # as a map/skill name) would force odd renderings; only core terms keep them.
    sources = []
    for path in SOURCE_DIR.glob("units.*.json"):
        if path.name != "units.glossary.json":
            sources.extend(u["source"] for u in json.loads(path.read_text())["units"])
    blob = "\u0001".join(sources)
    for zh in list(terms):
        if zh not in core and len(zh) <= 2 and blob.count(zh) > GENERIC_TERM_LIMIT:
            del terms[zh]
    # longest first so 金创药 wins over 金创
    ordered = sorted(terms.items(), key=lambda kv: -len(kv[0]))
    return ordered, doc.get("glossary_version", 1)


def terms_in(text: str, ordered) -> list[tuple[str, str]]:
    found = []
    covered = text
    for zh, en in ordered:
        if zh in covered:
            found.append((zh, en))
            covered = covered.replace(zh, "\u0000")
    return found


# -------------------------------------------------------------- translation


def unit_hash(unit) -> str:
    key = unit["source"] + "\0" + unit["group"]
    if unit.get("max_px"):
        key += f"\0{unit['max_px']}"  # a width budget asks for a different (shorter) answer
    return hashlib.sha256(key.encode()).hexdigest()[:24]


def translate_batch(batch, domain, model, cache, gversion):
    pv = f"{PROMPT_VERSION}+g{gversion}"
    result = {}
    todo = []
    for u in batch:
        hit = cache.get(unit_hash(u), domain, pv, model)
        if hit is not None:
            result[u["id"]] = hit
            tg.STATS.add(cached=1)
        else:
            todo.append(u)
    errors_text = ""
    too_wide: dict[str, str] = {}
    for _attempt in range(CONFIG["validation_attempts"]):
        if not todo:
            break
        terms = {}
        for u in todo:
            terms.update(dict(u["terms"]))
        glossary = "\n".join(f"{zh} => {en}" for zh, en in list(terms.items())[:160]) or "(none)"
        payload = json.dumps([{
            "id": u["id"], "zh": u["protected"],
            "context": u["ctx"], **({"max_chars": u["max_px"] // CELL_PX} if u.get("max_px") else {}),
        } for u in todo], ensure_ascii=False, indent=0)
        prompt = PROMPT.format(domain=domain, guide=DOMAINS[domain], glossary=glossary, payload=payload)
        if errors_text:
            prompt += RETRY_SUFFIX.format(errors=errors_text)
        try:
            # Big batches fail fast and are split: the proxy sometimes refuses
            # one prompt repeatedly ("I encountered an error ...").
            rows = tg.parse_json(tg.call_gemini(model, prompt, retries=2 if len(todo) > 1 else 4), "[")
        except (ValueError, json.JSONDecodeError) as ex:
            if _attempt >= 1 and len(todo) > 1:
                # a batch whose reply keeps breaking is split like a refused one
                half = len(todo) // 2
                tg.log(f"  {domain}: splitting a batch of {len(todo)} with broken replies ({ex})")
                result.update(translate_batch(todo[:half], domain, model, cache, gversion))
                result.update(translate_batch(todo[half:], domain, model, cache, gversion))
                return result
            errors_text = f"- the reply was not a valid JSON array ({ex})"
            continue
        except RuntimeError as ex:
            if len(todo) > 1:
                half = len(todo) // 2
                tg.log(f"  {domain}: splitting a failing batch of {len(todo)} ({ex})")
                result.update(translate_batch(todo[:half], domain, model, cache, gversion))
                result.update(translate_batch(todo[half:], domain, model, cache, gversion))
                return result
            tg.log(f"  {domain}: unit failed: {ex}")
            break
        by_id = {u["id"]: u for u in todo}
        errs, done = [], set()
        for r in rows if isinstance(rows, list) else []:
            if not isinstance(r, dict) or str(r.get("id")) not in by_id:
                continue
            u = by_id[str(r["id"])]
            if r.get("skip") is True:
                value = {"skip": True, "note": str(r.get("note") or "")[:200]}
            else:
                target, err, warn = validate(u, normalize(str(r.get("en", ""))), u["toks"])
                if err:
                    if err.startswith("too wide") and u.get("max_px"):
                        # keep the narrowest valid answer in case no attempt fits
                        loose = dict(u, max_px=None)
                        wide_target, wide_err, _ = validate(loose, normalize(str(r.get("en", ""))), u["toks"])
                        if not wide_err and (u["id"] not in too_wide or len(wide_target) < len(too_wide[u["id"]])):
                            too_wide[u["id"]] = wide_target
                    errs.append(f"- id {u['id']} ({u['protected']}): {err}")
                    continue
                value = {"en": target, "warn": warn, "note": str(r.get("note") or "")[:200]}
            result[u["id"]] = value
            cache.put(unit_hash(u), domain, pv, model, value)
            done.add(u["id"])
        for u in todo:
            if u["id"] not in done and not any(e.startswith(f"- id {u['id']} ") for e in errs):
                errs.append(f"- id {u['id']} ({u['protected']}): missing from your answer")
        todo = [u for u in todo if u["id"] not in done]
        errors_text = "\n".join(errs)
    for u in todo:
        if u["id"] in too_wide:
            # shown wider than its slot (reported by the layout check) beats Chinese
            result[u["id"]] = {"en": too_wide[u["id"]], "warn": "over the width budget", "note": ""}
            continue
        result[u["id"]] = {"error": errors_text[:300] or "no valid answer"}
    return result


def review_batch(batch, domain, model, cache):
    terms = {}
    for u in batch:
        terms.update(dict(u["terms"]))
    glossary = "\n".join(f"{zh} => {en}" for zh, en in list(terms.items())[:160]) or "(none)"
    payload = json.dumps([{
        "id": u["id"], "zh": u["protected"], "en": u["protected_en"], "context": u["ctx"],
        **({"max_chars": u["max_px"] // CELL_PX} if u.get("max_px") else {}),
        **({"qa_warning": u["warn"]} if u.get("warn") else {}),
    } for u in batch], ensure_ascii=False, indent=0)
    key = hashlib.sha256("\0".join([REVIEW_PROMPT_VERSION, model, domain, payload]).encode()).hexdigest()
    hit = cache.rget(key)
    if hit is not None:
        tg.STATS.add(cached=1)
        return hit
    prompt = REVIEW_PROMPT.format(domain=domain, guide=DOMAINS[domain], glossary=glossary, payload=payload)
    for _ in range(CONFIG["validation_attempts"]):
        try:
            rows = tg.parse_json(tg.call_gemini(model, prompt, retries=3), "[")
            if isinstance(rows, list):
                cache.rput(key, rows)
                return rows
        except (ValueError, json.JSONDecodeError, RuntimeError) as ex:
            tg.log(f"  review {domain}: {type(ex).__name__}: {str(ex)[:100]}")
    return []


def in_sample(unit, rate: float) -> bool:
    return int(sha256("review\0" + unit["source"])[:8], 16) / 0xFFFFFFFF < rate


def make_ctx(unit) -> dict:
    c = unit["context"]
    ctx = {"where": (c.get("where") or [])[:2]}
    if c.get("fields"):
        ctx["fields"] = c["fields"][:3]
    if c.get("kinds"):
        ctx["kinds"] = c["kinds"][:3]
    if c.get("speakers"):
        ctx["speakers"] = c["speakers"][:3]
    line = code_line((c.get("where") or [""])[0])
    if line:
        ctx["code"] = line
    return ctx


def load_catalog(domain):
    path = EN_DIR / f"{domain}.json"
    if not path.exists():
        return {}
    doc = json.loads(path.read_text())
    if doc.get("schema_version") != 1 or doc.get("domain") != domain or doc.get("locale") != "en":
        raise SystemExit(f"{path}: unknown schema/domain/locale, refusing to merge")
    return {e["key"]: e for e in doc["entries"]}


def run_domain(domain, args, cache, glossary, gversion):
    started = time.time()
    calls_before = tg.STATS.calls
    seconds_before = tg.STATS.seconds
    doc = json.loads((SOURCE_DIR / f"units.{domain}.json").read_text())
    if doc.get("schema_version") != 1 or doc.get("domain") != domain:
        raise SystemExit(f"units.{domain}.json: unknown schema/domain")
    existing = load_catalog(domain)
    budgets = {}
    if args.budgets:
        bdoc = json.loads(Path(args.budgets).read_text())
        if bdoc.get("format") != "xlqy-i18n-width-budgets" or bdoc.get("version") != 1:
            raise SystemExit(f"{args.budgets}: unknown format/version")
        # every fixed slot carries its width limit, so reruns stay stable
        budgets = {b["source"]: int(b["max_px"]) for b in bdoc["budgets"] if b["domain"] == domain}

    # one translation unit per distinct source
    by_source: dict[str, dict] = {}
    for u in doc["units"]:
        if sha256(u["source"]) != u["source_sha256"]:
            raise SystemExit(f"units.{domain}.json: hash mismatch for {u['key']!r}")
        s = by_source.setdefault(u["source"], {"source": u["source"], "keys": [], "context": u["context"],
                                               "max_px": u.get("max_px")})
        s["keys"].append(u["key"])
        if u.get("max_px"):
            s["max_px"] = min(s["max_px"] or 10**6, u["max_px"])
    units = list(by_source.values())
    if args.limit:
        units = units[: args.limit]
    skipped_local, work = [], []
    for n, u in enumerate(units):
        if budgets.get(u["source"]):
            u["max_px"] = min(u["max_px"] or 10**6, budgets[u["source"]])
        locked = [existing[k] for k in u["keys"] if k in existing and existing[k]["status"] in ("reviewed", "locked")]
        if len(locked) == len(u["keys"]):
            continue
        if args.only_missing and all(k in existing and existing[k]["source_sha256"] == sha256(u["source"])
                                     for k in u["keys"]):
            continue
        if adjacent_captures(u["source"]):
            skipped_local.append({"source": u["source"], "reason": "adjacent placeholders (cannot be matched back)"})
            continue
        core = u["source"].strip()
        if not has_cjk(core):
            skipped_local.append({"source": u["source"], "reason": "no Chinese text"})
            continue
        if ASSET.search(core) and ("/" in core or "\\" in core):
            skipped_local.append({"source": u["source"], "reason": "asset path"})
            continue
        u["protected"], u["toks"], u["lead"], u["trail"] = protect(u["source"])
        u["id"] = str(n)
        u["group"] = context_group(u)
        u["terms"] = terms_in(core, glossary)
        if domain == "items.description":
            name = u["keys"][0].split(":", 1)[-1]
            gl = dict(glossary).get(name)
            if gl:
                u["terms"] = [(name, gl)] + [t for t in u["terms"] if t[0] != name]
        u["ctx"] = make_ctx(u)
        if domain == "items.description":
            u["ctx"]["item"] = u["keys"][0].split(":", 1)[-1]
        work.append(u)
    if domain in SCRIPT_DOMAINS:
        order = script_order()

        def pos(u):
            sid = u["group"][len("task_ir:"):] if u["group"].startswith("task_ir:") else u["group"]
            return order.get((sid, u["source"]), 10**6)
        work.sort(key=lambda u: (u["group"], pos(u), u["source"]))
    else:
        work.sort(key=lambda u: (u["group"], u["context"].get("where", [""])[0]))
    size = args.batch_size or (30 if domain.endswith("description") else 40)
    batches, cur = [], []
    for u in work:
        if cur and (len(cur) >= size or (cur[-1]["group"] != u["group"] and len(cur) >= size // 2)):
            batches.append(cur)
            cur = []
        cur.append(u)
    if cur:
        batches.append(cur)
    tg.log(f"{domain}: {len(doc['units'])} units, {len(units)} distinct, {len(work)} to translate in "
           f"{len(batches)} batches, {len(skipped_local)} skipped locally")
    bulk = CONFIG["models"]["bulk"]
    results = {}
    with cf.ThreadPoolExecutor(max_workers=CONFIG["concurrency"]) as ex:
        futs = [ex.submit(translate_batch, b, domain, bulk, cache, gversion) for b in batches]
        for n, f in enumerate(cf.as_completed(futs), 1):
            results.update(f.result())
            if n % 5 == 0 or n == len(batches):
                tg.log(f"  {domain}: batch {n}/{len(batches)} ({tg.STATS.calls} calls, {tg.STATS.cached} cached)")

    for u in work:
        r = results.get(u["id"], {"error": "no result"})
        u["result"] = r
        if r.get("en"):
            u["target"] = r["en"]
            u["warn"] = r.get("warn", "")
            u["note"] = r.get("note", "")
            core_en = r["en"][len(u["lead"]): len(r["en"]) - len(u["trail"]) if u["trail"] else None]
            # re-protect for the reviewer
            u["protected_en"] = core_en
            for i, t in enumerate(u["toks"]):
                u["protected_en"] = u["protected_en"].replace(t, f"⟦{i}⟧", 1)

    # review: deterministic sample + everything with a QA warning
    review_changes, review_flags = [], []
    if not args.skip_review:
        scope = main_story_scope() if args.review_main_story else None
        for u in work:
            u["main_story"] = bool(scope) and in_main_story(u, scope)
        cand = [u for u in work if u.get("target") and (u.get("warn") or u["main_story"]
                                                         or in_sample(u, args.review_rate))]
        rbatches = [cand[i:i + 40] for i in range(0, len(cand), 40)]
        tg.log(f"  {domain}: reviewing {len(cand)} units in {len(rbatches)} batches")
        model = CONFIG["models"]["review"]
        with cf.ThreadPoolExecutor(max_workers=CONFIG["concurrency"]) as ex:
            outs = list(ex.map(lambda b: (b, review_batch(b, domain, model, cache)), rbatches))
        for b, rows in outs:
            by_id = {u["id"]: u for u in b}
            for u in b:
                u["reviewed"] = True
            for r in rows if isinstance(rows, list) else []:
                if not isinstance(r, dict) or str(r.get("id")) not in by_id:
                    continue
                u = by_id[str(r["id"])]
                reason = str(r.get("reason") or "")[:200]
                en = normalize(str(r.get("en") or ""))
                if en and en != u["protected_en"]:
                    target, err, warn = validate(u, en, u["toks"])
                    if not err:
                        review_changes.append({"source": u["source"], "before": u["target"], "after": target,
                                               "reason": reason})
                        u["target"] = target
                        u["warn"] = warn
                        u["fixed"] = True
                if r.get("flag") is True:
                    u["flag"] = reason or "review flag"
                    review_flags.append({"source": u["source"], "target": u.get("target"), "reason": reason})
        tg.log(f"  {domain}: review changed {len(review_changes)}, flagged {len(review_flags)}")

    # export
    out = []
    for key, e in existing.items():
        if e["status"] in ("reviewed", "locked"):
            out.append(e)
    kept = {e["key"] for e in out}
    model_id = CONFIG["models"]["bulk"]
    skipped_model, failed = [], []
    for u in work:
        r = u["result"]
        if r.get("skip"):
            skipped_model.append({"source": u["source"], "reason": r.get("note") or "model: not player text"})
            continue
        if not u.get("target"):
            failed.append({"source": u["source"], "error": r.get("error", "")})
            continue
        checks = []
        if u.get("warn"):
            checks.append("qa-warning")
        if u.get("reviewed"):
            checks.append("llm-review")
        if u.get("fixed"):
            checks.append("llm-review-fixed")
        if u.get("flag"):
            checks.append("flagged")
        if u.get("main_story"):
            checks.append("main-story")
        note = "; ".join(x for x in (u.get("warn"), u.get("flag"), u.get("note")) if x)[:300]
        for key in u["keys"]:
            if key in kept:
                continue
            entry = {
                "key": key, "source": u["source"], "source_sha256": sha256(u["source"]),
                "target": u["target"], "status": "machine", "model": model_id,
                "prompt_version": PROMPT_VERSION, "checks": checks,
            }
            if note:
                entry["note"] = note
            out.append(entry)
            kept.add(key)
    # keys whose units were not in this run (e.g. --limit, --only-missing)
    # keep their previous machine entry
    if args.limit or args.only_missing:
        for key, e in existing.items():
            if key not in kept:
                out.append(e)
    out.sort(key=lambda e: e["key"])
    EN_DIR.mkdir(parents=True, exist_ok=True)
    catalog = {"schema_version": 1, "locale": "en", "domain": domain, "glossary_version": gversion,
               "entries": out}
    (EN_DIR / f"{domain}.json").write_text(json.dumps(catalog, ensure_ascii=False, indent=1) + "\n")
    stats = {
        "units": len(doc["units"]), "distinct_sources": len(units), "translated_sources": sum(1 for u in work if u.get("target") and not u["result"].get("skip")),
        "catalog_entries": len(out), "skipped_local": len(skipped_local), "skipped_model": len(skipped_model),
        "failed": len(failed), "qa_warnings": sum(1 for u in work if u.get("warn")),
        "reviewed": sum(1 for u in work if u.get("reviewed")), "review_changes": len(review_changes),
        "review_flags": len(review_flags),
        "main_story_reviewed": sum(1 for u in work if u.get("main_story") and u.get("reviewed")),
        "proxy_calls": tg.STATS.calls - calls_before,
        "proxy_call_seconds": round(tg.STATS.seconds - seconds_before), "wall_seconds": round(time.time() - started),
    }
    WORK_DIR.mkdir(parents=True, exist_ok=True)
    if args.only_missing:
        merge_work(domain, stats, failed, skipped_local + skipped_model, work, review_changes, review_flags)
        tg.log(f"{domain}: done (only missing) {json.dumps(stats)}")
        return stats
    work_doc = {
        "format": "xlqy-i18n-domain-work", "version": 1, "domain": domain, "date": tg.now(),
        "prompt_version": PROMPT_VERSION, "review_prompt_version": REVIEW_PROMPT_VERSION,
        "models": CONFIG["models"], "stats": stats,
        "failed": failed, "skipped": skipped_local + skipped_model,
        "qa_warnings": [{"source": u["source"], "target": u.get("target"), "warning": u["warn"]}
                        for u in work if u.get("warn")],
        "review_changes": review_changes, "review_flags": review_flags,
    }
    (WORK_DIR / f"{domain}.json").write_text(json.dumps(work_doc, ensure_ascii=False, indent=1) + "\n")
    tg.log(f"{domain}: done {json.dumps(stats)}")
    return stats


def merge_work(domain, stats, failed, skipped, work, review_changes, review_flags):
    """--only-missing: fold this run into the domain's work file instead of
    replacing it. Sources handled now drop their previous failed/skipped
    rows; the run's stats are appended to `only_missing_runs`."""
    path = WORK_DIR / f"{domain}.json"
    doc = json.loads(path.read_text()) if path.exists() else {
        "format": "xlqy-i18n-domain-work", "version": 1, "domain": domain, "failed": [], "skipped": [],
        "qa_warnings": [], "review_changes": [], "review_flags": [],
    }
    if doc.get("format") != "xlqy-i18n-domain-work" or doc.get("version") != 1 or doc.get("domain") != domain:
        raise SystemExit(f"{path}: unknown format/version/domain, refusing to merge")
    handled = {u["source"] for u in work} | {s["source"] for s in skipped}
    for name in ("failed", "skipped", "qa_warnings", "review_changes", "review_flags"):
        doc[name] = [row for row in doc.get(name, []) if row.get("source") not in handled]
    doc["failed"] += failed
    doc["skipped"] += skipped
    doc["qa_warnings"] += [{"source": u["source"], "target": u.get("target"), "warning": u["warn"]}
                           for u in work if u.get("warn")]
    doc["review_changes"] += review_changes
    doc["review_flags"] += review_flags
    doc.setdefault("only_missing_runs", []).append(dict(stats, date=tg.now()))
    path.write_text(json.dumps(doc, ensure_ascii=False, indent=1) + "\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only-missing", action="store_true",
                    help="translate only units without a current entry; every other entry and the "
                         "work file's earlier rows are kept (no rerun of cached answers)")
    ap.add_argument("--domain", action="append", required=True, choices=sorted(DOMAINS))
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--batch-size", type=int, default=0)
    ap.add_argument("--skip-review", action="store_true")
    ap.add_argument("--review-rate", type=float, default=0.1)
    ap.add_argument("--review-main-story", action="store_true",
                    help="review every unit of the main story (main_story_e2e_catalogue) with the review model")
    ap.add_argument("--budgets", default="", help="width budgets (xlqy-i18n-width-budgets JSON)")
    ap.add_argument("--concurrency", type=int, default=0, help="override config.json concurrency")
    args = ap.parse_args()
    if args.concurrency:
        CONFIG["concurrency"] = args.concurrency
    cache = tg.Cache(CONFIG.get("domain_cache_path", "~/.cache/xlqy-i18n/domain-cache.sqlite"))
    glossary, gversion = load_glossary()
    for domain in args.domain:
        run_domain(domain, args, cache, glossary, gversion)
    tg.log("run stats", json.dumps({"calls": tg.STATS.calls, "cached": tg.STATS.cached,
                                    "transport_retries": tg.STATS.transport_retries,
                                    "call_seconds": round(tg.STATS.seconds)}))


if __name__ == "__main__":
    main()
