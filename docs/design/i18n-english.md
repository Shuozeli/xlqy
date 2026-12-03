# English version and i18n design (draft, 2026-11-19)

Goal: ship an English version of the remake without changing game logic,
save data or the original Chinese experience. Translations are produced by an
LLM (Gemini via the Antigravity CLI / API on `build-host`), driven by a
terminology table, cached, reviewed and QA-checked by scripts.

The document has four parts: (1) inventory of every Chinese text source with
counts, (2) the identity problem, (3) architecture and translation pipeline,
(4) phase plan with estimates. Open decisions are collected in section 6.

All numbers come from a read-only scan of this checkout on 2026-11-19.
"Unique" means distinct strings; "hanzi" counts CJK ideographs only
(punctuation and markup excluded). The scan scripts are in section 7 and should
become `tools/i18n/inventory.py`.

---

## 1. Inventory of user-visible Chinese text

### 1.1 Summary

| Bucket | Unique strings | Hanzi | Notes |
|---|---:|---:|---|
| Proper nouns (glossary: items, NPCs, monsters, pets, maps, skills, task titles) | 4,242 | ~15,500 | Must be translated first and locked; reused everywhere |
| Data catalogues + task/dialogue text, **excluding quiz** (deduplicated) | 23,678 | 373,888 | Main translation volume |
| ~~Quiz bank `data/questions/questions.json`~~ | – | – | Removed with the quiz on 2026-11-19 (D6) |
| Code literals shown to users (client, web, server, launcher, Electron) | ~3,100 | ~18,500 | Need extraction and wrapping first |
| Marketing site + download template (`site/`, `dist/site-template`) | ~290 | ~3,500 | Separate, static |
| UI art with baked text | ~40-60 images (estimate) | – | Needs OCR confirmation |

For scale: 374k hanzi is about 250k English words (roughly a 900-page novel).
Plan the LLM run as several million tokens including glossary context,
retries and a review pass. The cost is small; review time is the real cost.

### 1.2 Data declarations (`data/`)

Deduplicated in this order (a string counted in an earlier row is not counted
again in "new").

| Source | Field(s) | Unique | Hanzi | New after dedup (unique / hanzi) |
|---|---|---:|---:|---:|
| `data/items/catalogue.fbs` (FlatBuffers, `ItemDefinitionStorage`) | `name` | 2,114 | 7,677 | 2,114 / 7,677 |
| same | `description` | 983 | 14,174 | 982 / 14,169 |
| `data/skills/**` + `skills/catalogue.fbs` | `name` | 246 | 961 | 237 / 932 |
| same | `description` | 220 | 2,237 | 220 / 2,237 |
| `data/npcs/catalogue.json` | `name` | 602 | 1,839 | 585 / 1,779 |
| `data/monsters/*.json` | `name`, `unique_names` | 1,444 | 4,784 | 800 / 2,849 |
| `data/pets/catalogue.json` | `name` | 175 | 465 | 26 / 56 |
| `data/maps/**` | `name`, `label`, `area`, `map` | 113 | 433 | 112 / 429 |
| `data/maps/**` | `failure_message` | 4 | 52 | 4 / 52 |
| `data/tasks/task_presentation.json`, `task_objectives.json`, `data/quests/*.json` | task ids / titles | 387 | 1,691 | 368 / 1,615 |
| same | `description`, `requirement_text`, `reward_text`, `task_type`, `chapter`, `category` | 2,958 | 65,688 | 2,957 / 65,684 |
| `data/tasks/task_ir.json` client talk scripts (948) + `data/dialogues/maps/**` (679 files) | dialogue `text` | 9,496 | 220,463 | 9,493 / 220,326 |
| same | choice labels (`Select`, `options`) | 1,560 | 13,517 | 1,500 / 12,919 |
| same | speakers (incl. 签 names, 主角) | 1,235 | 5,275 | 503 / 2,282 |
| `task_ir.json` server scripts (2,640) | `SendMsgToSpc/World/Map` arg 0 | 2,978 | 37,615 | 2,940 / 37,311 |
| same | `AddChoice` (3 columns), `ChoiceTitle`, `InputValue` | 1,178 | 4,656 | 591 / 2,365 |
| `data/goals`, `dungeons`, `afk`, `social`, `operations`, `gathering`, `items/*.json` (shops, crafting, mounts...) | `name`, `title`, `description`, ... | 1,054 | 4,234 | 203 / 1,099 |
| ~~`data/questions/questions.json`~~ (removed 2026-11-19) | `question`, `answers` | 61,300 | 516,386 | 61,016 / 515,773 |
| **Total excluding quiz** | | | | **23,678 / 373,888** |
| **Total** | | | | **84,651 / 889,554** |

Notes:

- `data/dialogues/maps/**` (kmscript export) overlaps 98% with the client
  talk scripts in `task_ir.json` (7,384 of 7,514 lines). One translation unit
  serves both.
- Placeholders and markup in script text: `『%s』` 1,217 occurrences (almost all
  in `SendMsgToWorld`), bare `%s` 5, `<color=r,g,b>…</color>` 1,013,
  `<BR>` 442, `$变量` inside text 2. Dialogue lines have essentially no runtime
  placeholders.
- `MsgLog` (683 unique) is an audit log (`TaskWorldAction::AuditLog`), not shown
  to players. Do not translate.
- Many CJK strings in `data/` are **not text**: asset paths
  (`\Skill\释家\...`, `.Img`, `.wav`, `.chr`), spawn ids, template ids, script
  paths, task variable names (`$风波无定`), sprite action keys (`站立`, `攻击`).
  The scan above counts display fields only. About 2.3M further hanzi live in
  such identity fields (for example `monsters` `spawn_id` alone is 2.2M).
- `task_ir.json` host calls with item/NPC/map names (`GiveItem` 3,611 calls,
  `GetItem`, `TakeItem`, `GiveTaskItem`, `CompString`, `SetItemName`,
  `AddNpc`, `GetNpcNum`, `AddMapNpcPos`, ...) are **identity operands** and are
  never translated. Their display goes through the glossary (section 2).

### 1.3 Code literals

String literals that contain CJK, comments excluded. "Test-only" literals
(test files, `#[cfg(test)]` modules, `tests/`, fixtures) are listed separately
and are not translated.

| Area | Prod unique | Hanzi | Files | Test-only unique | Breakdown / hot spots |
|---|---:|---:|---:|---:|---|
| `client/src` (Bevy + egui UI) | 499 | 1,999 | 97 | 375 | 36 identity names, 68 format strings. Hot: `assistant/config_file` (71, original config file keys: identity), `screen_ui/hud/popups.rs` (55, many map names), `social/view.rs` (54), `skills/hint.rs` (42), HUD buttons `任务[T]`, chat channels `世界频道[ALT+1]` |
| `client/crates/*` (core, wire, app, web-facade) | 1,041 | 5,963 | 90 | 779 | `core/src/action_feedback/wording` 322 strings / 2,828 hanzi (server reason code -> Chinese wording; already key-based), `core/src/item_hint` 122, `core/src/assistant` 122, `core/src/text.rs` 91, `web-facade/src/game` 80, `wire/src/assistant_editor` 52 |
| `server/crates/server/src` | 1,191 | 6,994 | 88 | 3,228 | 224 identity names (starter pack items etc.), 224 format strings, ~30 internal errors (`anyhow!`/`bail!`). Hot: `rewards/ambassador.rs` 75 (menu built in code), `guild.rs` 70, `session/status_strip/hint.rs` 58, `crafting.rs` 43, `equipment_progression/*` 62, `session/operations.rs` 37, `rewards/schedule.rs` 33, `pet_mount/trials.rs` 29, `session/instance.rs` 27, `assistant/quest_mode.rs` 26, `dungeon.rs` 24 |
| `server/crates/shared/src` | 101 | 406 | 7 | 225 | `player_log/text.rs` 45 (rendered at read time: good), `afk/codec.rs` 14, `chat_channel.rs` |
| `web-companion/src` (React + Mantine) | 309 literals + 107 JSX text nodes | 1,250 + 534 | 37 | 0 | `WelfarePanel` 29, assistant pages 26, `afk_model.ts` 25, `ItemDrawer` 24, `Guild` 23, plus `index.html` (2) |
| `desktop/electron` | 18 | 161 | 5 | 5 | error dialogs in `content.js`, `main.js`, `mode.js` |
| `launcher/` (Tauri) | 77 + 14 HTML text | 772 + 58 | 9 | 3 | `xlqy-launcher-core` errors 30, `ui/main.js` 28, `xlqy-launcher` 23 |
| `site/pages` + `dist/site-template` | 19 + 231 text, 42 text | 148 + 2,829, 485 | 4 | 0 | download/guide/gallery pages (static, out of game) |

Roughly **3,100 user-facing code strings, ~18,500 hanzi**, of which ~1,000
are format strings with `{}`/`${}` arguments.

### 1.4 Text on the wire today

All server-to-client display text is already Chinese strings in FlatBuffers
tables. Relevant fields (`schema/protocol/*.fbs`):

| Table | Field(s) | Kind |
|---|---|---|
| `S2cDialogueNode` | `speaker`, `text`, `choices[].label`, `choices[].columns`, `presentation.speaker_text`, `presentation.pages[].plain_text` + `glyphs` | display; `node_id` and choice `id` are stable source-derived ids |
| `DialoguePage.glyphs` | `font_index` into `song12.fon` (CP936 layout, done server side in `task_ir.rs::source_dialogue_pages`, 4 lines/page, 310 or 422 px line width, break per character) | layout |
| `S2cChat` | `from`, `text` (System channel carries `SendMsgTo*` results) | display |
| `TaskLifecycleRecord` | `title`, `task_type`, `npc_names`, `requirement_text`, `description`, `reward_text`, `failure_reason` | display, `id` is identity |
| `S2cCatalogue` | `SnapItemDef.name` (identity key), `description`; `SnapSkillEntry.name`; `SnapSkillLevel.partner/prof/guild/relation/location` | mixed |
| `ItemSlot.name` | item template key | identity |
| `NpcView.name` | template name | identity + display |
| ~50 `reason:string` fields | rejection reasons; client maps known English codes to Chinese wording, Chinese reasons pass through | mixed |
| `S2cQuestResult.messages` | dialogue lines | display |

There is no locale concept anywhere yet (no `locale`/`language` field in
schema, server or clients).

### 1.5 Text baked into images

`assets/ui` has 1,150 PNGs. After removing heads (379), portraits (102),
hero frames (215), digits, cursors, markers and effect animations, **127
distinct images** remain (frame `_f000`/`_f001` pairs counted once). Code
comments confirm baked labels (for example `人物状态.img` "baked labels and row
rules" in `client/src/screen_ui/social/view.rs`, the TopTen band "baked 风云榜
glyphs" in `client/src/screen_ui/player_log/layout.rs` and
`docs/web-companion/design.md`).

The OCR pass of Phase 3 replaced this estimate: 31 images carry baked text
(191 labels), see §11. Original estimate (images were not visually
inspected for this document):

| Group | Images | Likely text | Priority |
|---|---:|---|---|
| Panels with title band / row labels: `items/panel-*` (inventory, shop, store, vending, crafting, system, exit, gold, top-ten), `character-team/*-panel`, `tasks/task_log_panel`, `task_query_panel`, `trade/panel`, `guild/panel`, `friend/panel`, `message-box/panel`, `session/login-panel`, `character-panel`, `character-creation/creation-panel`, `game-hud/main-panel`, `status-panel`, `target-panel` | ~28 | titles and fixed field labels (属性, 力量, 金钱...) | High: seen every session |
| Buttons: `game-hud/button-*` (18 HUD buttons, original `face/button/任务.img`, `技能.img` ...), panel buttons (`action-button`, `team-button`, `nearby-button`, `task_action_button`, `query_action_button`, ...) | ~30 x 2 frames | some carry 2-character labels, HUD ones may be icon-only | High |
| Help sheets: `items/help-keyboard`, `help-interface`, `help-wuxing`, `panel-game-help` | 4 | dense text | Medium (replace with rendered text page) |
| World map `items/panel-world-map` | 1 | place names | Medium |
| Chat/channel icons (`chat-channel-icon`, 公/区/近/队/派/私/系 badges) | ~3 | single hanzi | Medium |
| Map tiles, NPC/monster sprites, item icons | thousands | shop signs in town tiles at most | Not translated |

### 1.6 Fonts and metrics

- Bevy/egui client: the only font is the original `KmDotFont` `song12.fon`,
  converted to a pixel TTF at build time (`client/src/source_font`), 12 px,
  **12 px CJK cells and 6 px fixed ASCII cells**, black outline. Fallbacks:
  `client/assets/fonts/cjk-symbols.otf` (34 KB) and `cjk.ttf` (Droid Sans
  Fallback, 3.9 MB).
- The server lays out dialogue pages with the same metrics (6 px per ASCII
  byte, 12 px per GBK pair) and breaks lines per character; it also encodes
  through `encoding_rs::GBK`. ASCII is covered; curly quotes, em dashes,
  ellipsis `…` and accented letters are only covered as full-width GBK glyphs
  (12 px) or not at all.
- English in a 6 px monospace cell is readable but wide. Rule of thumb for
  zh -> en: 1 hanzi becomes 3-4 Latin characters, so a label grows from
  `12n` px to `18n-24n` px (**1.5x-2x width**). Examples: 背包 24 px ->
  "Inventory" 54 px; 确定 24 px -> "OK" 12 px; 力量 24 px -> "Strength" 48 px
  (or "STR" 18 px).
- Dialogue box: 310 px with portrait = 51 ASCII cells x 4 lines (~200 chars
  per page) vs 25 hanzi x 4 lines. Average dialogue line is 23 hanzi
  (~85 English chars) so most lines still fit one page, long ones need more
  pages, and English needs **word wrap** instead of per-character breaks.
- `web-companion` uses system fonts (`system-ui, PingFang SC, ...`); English
  is easy there. Its JS budget is the constraint: **168.2 KiB of 170.9 KiB gzip
  used** (`scripts/bundle-budget.mjs`), so translation tables cannot live in
  the JS bundle without a budget change. The facade `.wasm` has no budget.

---

## 2. The identity problem

Chinese strings are keys in many places. Translation must be display-only.

| Identity use | Where | Rule |
|---|---|---|
| Item template key | `ItemSlot.name`, `SnapItemDef.name`, `items.rs` `by_name`, saves, trade, shops, crafting recipes, `GiveItem/GetItem/TakeItem/CompString/SetItemName` | Keep Chinese. Display through glossary `display(name)` |
| NPC / monster names | `NpcView.name`, `AddNpc`, `GetNpcNum`, `SetKillNpc`, kill objectives, `npc_names` in task records, dialogue file lookup | Keep Chinese |
| Map names | `LoadMap`, `AddMapNpc`, portals, `hud/popups.rs`, navigation | Keep Chinese |
| Task ids and variables | `GetTaskLog($风波无定)`, `task_vars` in saves, `TaskLifecycleRecord.id` | Keep Chinese |
| Choice labels compared in code | `assistant/quest_mode.rs` (`我是来领取每天10次的特殊奖励`), e2e tests pick options by label | Server compares **source** labels; clients select by choice `id` |
| GBK byte caps | `AddChoice` columns capped at 20 bytes, `ChoiceTitle` 50, `input_max_bytes` | Caps apply to the source string inside the VM only |
| Asset keys | `.Img`/`.chr`/`.wav` paths, sprite actions (站立, 攻击, 骑行) | Never translated |
| Original assistant config file | `client/src/assistant/config_file` keys (`自动修理`, `金怪逃跑`) | File format keys stay Chinese; labels shown are translated separately |
| Player content | character names, guild names/notices, chat, stall titles | Never translated |
| Saves / DB | anything persisted | Never contains translated text. Locale-specific text is produced only when sending |

Principles:

1. **Localize at the edge.** Game logic, the task VM, saves and comparisons
   always see the Chinese source. Text is localized in exactly two places: the
   server session send path (per recipient) and the client presentation layer.
2. **Append, never replace, identity fields.** Where a field is both key and
   display (`SnapItemDef.name`, `NpcView.name`, `SnapSkillEntry.name`), add a
   new `display_*` field (FlatBuffers append-only) and keep the key.
3. **Pure display fields are replaced in place** for the session's locale
   (dialogue `text`, `speaker`, choice `label`, `plain_text`/`glyphs`, chat
   `text` of System messages, task record texts). Their ids stay the same.
4. **Bare Chinese literals in code are keys by default.** Display text must be
   wrapped (`tr!`/`t()`), and a ratchet test lists every remaining bare CJK
   literal in non-test code as an approved key.

---

## 3. Architecture

### 3.1 Locale selection

| Client | Where chosen | Transport |
|---|---|---|
| Desktop (launcher -> Electron -> Bevy WASM) | Launcher settings page ("界面语言 / Language"), stored in the launcher config next to the install; default from OS locale (`zh*` -> Chinese, else English) | Passed to Electron as an argument, then to the page; the client sends it at login |
| Web client | Settings toggle, default from `navigator.language`, remembered in `localStorage` (per-browser convenience) | Sent at login |
| Server | Per session, from `C2sLogin.locale` / `C2sRegister.locale` (new appended `Locale` enum: `ZhCn = 0`, `En = 1`). Absent = `ZhCn`, so old clients are unchanged | Session field; can be changed in game with a new `C2sSetLocale` (server re-sends catalogue display data) |

Unknown enum values fail closed: the login is rejected with
`unsupported_locale`, it does not fall back silently. The locale is not stored
in the character save (it is a client preference); an optional account-level
preference can come later.

### 3.2 Who localizes what

Recommended split (decision D1):

| Text | Localized by | Why |
|---|---|---|
| Client chrome: HUD, panels, tooltips labels, settings, assistant UI, `action_feedback` wording, item hint labels | Client (Rust core, compiled-in tables) | Static, small, already client-owned (reason codes -> wording) |
| Web-only TSX strings | Client, served from the facade WASM (`facade.t(key)`), not JS | JS budget has 2.7 KiB headroom |
| Entity display names (items, NPCs, monsters, maps, skills, pets, tasks) | Server sends a per-locale **name table** once in `S2cCatalogue` (`display_names:[TextPair]`, ~4.2k pairs, ~100 KB raw) plus appended `display_name`/`display_description` fields | One `display(name)` lookup on every client; keys stay Chinese |
| Dialogue, choices, task log texts, script system messages, server Rust messages, ambassador/reward menus | Server, per recipient at send time | The server has the template before formatting; world broadcasts reach players of different locales; all three clients benefit; avoids a multi-MB client download |
| Dialogue page layout (`DialoguePage.glyphs`) | Server, locale-aware wrapper (word wrap for `En`) | Keeps one layout authority; clients unchanged |
| Player content | Nobody | – |

Alternative (client-side message catalogue keyed by source hash) is listed in
D1. It is rejected as the default because the dialogue and script volume
(~370k hanzi -> ~1.5 MB English) would have to be shipped to every client, and
server-side formatted strings would have to be reverse-matched against
templates.

### 3.3 Message keys and placeholders

- **Script text** (`Talk`, `Select`, `SendMsgTo*`, `AddChoice`, `ChoiceTitle`,
  `InputValue`): key = `sha256(domain + "\0" + source_text)[..16]`. The source
  text is the template; the VM keeps formatting with the source for logic, and
  additionally records `(template, args)` on the produced action. The edge
  localizer looks up the template, checks the placeholder count matches, and
  formats the English template with the same args.
- **Args**: each arg is typed when the host function knows it (player name,
  number, item name, NPC name, map name, raw). Entity-name args are passed
  through the glossary; player names and numbers are untouched. Untyped args
  are inserted verbatim.
- **Server Rust messages**: replace `format!("...中文 {}", x)` on user-facing
  paths with `tr!(locale, "...中文 {}", x)`. The Chinese literal stays as the
  key (gettext style), so code reads the same and extraction is mechanical.
  Named args (`{label}`, `{max_party}`) are preferred so English can reorder.
- **Client Rust**: same `tr!` macro in `client/crates/core` (shared by Bevy
  and the facade). `action_feedback::wording::message(reason)` becomes
  `message(reason, locale)`; it is already keyed by reason code.
- **TS**: `t('背包')`-style calls resolved through the facade; a lint rule
  (ESLint `no-restricted-syntax` on CJK literals outside `t()`) keeps it
  complete.
- **Markup**: `<color=r,g,b>…</color>`, `<BR>`, `『%s』`, `%s`, `{name}`,
  `${x}` are protected tokens. The translator sees them as `⟦0⟧`-style
  placeholders and QA verifies identical multisets.

### 3.4 Catalog format and loading (fail closed)

```
data/i18n/
  source/                 # generated by tools/i18n/extract.py, never edited by hand
    units.<domain>.json   # {schema_version, domain, units:[{key, source, context, max_px?, placeholders}]}
  glossary/
    terms.json            # {schema_version, entries:[{source, en, kind, note, status}]}
  en/
    <domain>.json         # {schema_version:1, locale:"en", domain, glossary_version,
                          #  entries:[{key, source_sha256, target, status, model, prompt_version, checks}]}
  en.fbs                  # compiled TextPack (server), generated
```

- Domains: `glossary`, `ui.client`, `ui.web`, `ui.launcher`, `server.messages`,
  `items.description`, `skills.description`, `tasks.text`, `dialogue`,
  `dialogue.choices`, `script.messages`, `script.choice_tables`, `misc`,
  (`quiz` was dropped when the quiz was removed on 2026-11-19).
- `status`: `machine`, `reviewed`, `locked` (human edited; the pipeline never
  overwrites `locked`).
- **Compile step** (`tools/i18n/compile`, Rust or Python) validates every
  file: schema version, locale, key uniqueness, `source_sha256` equals the
  current source unit, placeholder parity, no CJK residue, glyph coverage in
  `song12`. It writes `data/i18n/en.fbs` (sorted key -> string table, size
  prefixed like `catalogue.fbs`) for the server and generated Rust tables for
  the client UI (`include!` from `OUT_DIR`, same pattern as
  `source_font_registry.rs`).
- **Runtime**: the server loads `en.fbs` at startup and verifies its schema
  version and source digest set; a malformed pack refuses to start the server
  (no partial or untyped fallback). A **missing or stale entry** is not an
  error: the Chinese source is shown and a counter
  (`i18n_missing_total{domain}`) is incremented. This is the documented
  display fallback, not a protocol fallback.
- No JSON is served: translation data reaches clients only inside FlatBuffers
  messages (`S2cCatalogue`, dialogue, chat, task records) or compiled into the
  WASM/binaries. This keeps the no-JSON-serving guard and ratchet tests green.

### 3.5 Keeping translations in sync

- `extract.py` regenerates `source/units.*.json` from code and data in CI.
- Each translation records `source_sha256`. When the source changes, the
  entry becomes **stale**: the compiler drops it (Chinese shows), and the
  pipeline re-queues it with the previous English as a hint.
- `tools/i18n/check.py` reports `new / stale / orphan / missing` per domain.
  CI fails if a domain marked "complete" (in `data/i18n/coverage.json`) drops
  below 100% for `reviewed|locked|machine` entries (ratchet), and fails on any
  validation error.
- Orphans (source removed) are pruned automatically.

### 3.6 LLM translation pipeline (Gemini on `build-host`)

```
extract -> glossary build (proper nouns first) -> human glossary review/lock
        -> batch translate per domain -> automatic QA -> LLM review pass
        -> human spot check -> compile -> in-game QA (scripted screenshots)
```

| Step | Detail |
|---|---|
| Glossary first | 4,242 proper nouns + ~300 system terms (属性, 元神, 仙币, 经验, 声望, 五行, 儒/释/道 schools, 飞升, 仙/魔, 帮派, 坐骑...). Translate by kind with a style sheet: NPCs and places use pinyin or meaning (decision D3), items use meaning, skills use short evocative English. Name collisions checked (two sources -> same English is an error unless intended). Human reviews and locks the glossary before anything else runs |
| Batching | Units grouped by context: one NPC dialogue file / one task / one Rust module per batch, 30-80 units, so the model sees the conversation and speaker. Each batch carries only the glossary entries whose source appears in the batch (substring match), the style guide and the placeholder legend |
| Request/response | Structured JSON in and out (`[{key, source, context, max_px}] -> [{key, target}]`), schema-validated; bad responses are retried with the validation error appended, at most 3 times, then flagged |
| Cache | Keyed by `(source_sha256, glossary_version, prompt_version, model)` on `build-host` (SQLite in `~/xlqy-i18n-cache`), so reruns are free and resumable |
| QA (scripted) | placeholder/tag multiset parity; `<color>` balance; glossary enforcement (every glossary source found in the input must have its English term in the output); no CJK left; only glyphs `song12` covers (ASCII; map `“”‘’—…` to ASCII); length: rendered width with song12 metrics <= `max_px` for fixed UI slots, otherwise ratio warning above 4x; no trailing whitespace; consistent capitalization for UI labels |
| LLM review | A second Gemini pass with a reviewer prompt on a random 10% plus all QA warnings; it proposes fixes, never silently overwrites |
| Human review | Glossary 100%; UI chrome 100%; main story chapters sampled; status moves to `reviewed` / `locked` |
| Output | Writes `data/i18n/en/*.json`; the repo commit is the record (sync to the private GitHub mirror as usual) |

### 3.7 UI layout for English

- Each fixed text slot gets a `max_px` from the source layout (KmUiLabel rect
  widths already appear as constants in `client/src/screen_ui/**`). The
  extractor attaches it to the unit, and the LLM prompt asks for a short form
  when the budget is tight (for example stat names `STR/AGI/INT/CON`).
- A debug overlay in the Bevy client logs every label whose measured width
  exceeds its rect (`i18n_overflow` trace), and a scripted e2e run opens every
  panel in `En` and collects the overflow report (no manual screen control).
- Fallback strategies per slot: abbreviation from glossary, tooltip with the
  full text, ellipsis. Never rescale the source panels.
- Optional later: a proportional Latin pixel font (SIL OFL) for Latin glyphs
  instead of song12's 6 px fixed cells (decision D4).

### 3.8 Bundle and asset impact

| Artifact | Impact |
|---|---|
| Bevy WASM / Electron | + client UI tables, about 3k strings, ~60-100 KB raw English, compressed well under 40 KB |
| Facade WASM (web) | same tables (shared core) + TSX strings; no JS growth |
| Web JS bundle | `t()` helper only (<1 KB). Keep the 170.9 KiB budget |
| Server | `en.fbs` ~1.5-2 MB (dialogue + scripts + descriptions), loaded once |
| Login traffic | `S2cCatalogue` gains ~100 KB raw name table for `En` sessions only |
| UI art | per-locale overrides only for images with baked text (P3), tens of files |

---

## 4. Phase plan

Estimates are engineer-days for one person familiar with the code, LLM
translation runtime excluded (hours).

### Phase 0: foundations (6-8 days)

| # | Work | Days |
|---|---|---:|
| P0.1 | `Locale` enum in `common.fbs`, appended to `C2sLogin`/`C2sRegister`, `C2sSetLocale`; session field; fail-closed validation; launcher/Electron/web settings plumbing | 2 |
| P0.2 | `tools/i18n/extract.py` (code literals with test/identity classification, data fields, task IR) + `units.*.json`; port the scan from this document | 2 |
| P0.3 | Catalog schema, compiler (`en.fbs` + client `OUT_DIR` tables), server loader, `tr!` macro (server + client core), facade `t()` | 2-3 |
| P0.4 | Ratchet tests: bare CJK literal allowlist, placeholder parity, coverage ratchet, no-JSON guard still green | 1 |

### Phase 1 (MVP): chrome, names, system messages (10-14 days)

| # | Work | Units | Days |
|---|---|---:|---:|
| P1.1 | Glossary: generate, review, lock | ~4,500 | 2 (mostly review) |
| P1.2 | Client chrome: wrap and translate `client/src`, `client/crates/core` incl. `action_feedback` (322), item hint, assistant UI | ~1,500 | 3 |
| P1.3 | Web-companion TSX via facade `t()` | ~420 | 1.5 |
| P1.4 | Entity display: `S2cCatalogue.display_names`, `display_name`/`display_description` on `SnapItemDef`, `SnapSkillEntry`, `NpcView`; clients call `display()` everywhere a name is shown; item and skill descriptions | ~1,200 descriptions | 2 |
| P1.5 | Server Rust messages via `tr!` (guild, crafting, ambassador menus, dungeon, operations, status hints, player log) | ~940 | 2.5 |
| P1.6 | Layout pass: `max_px`, overflow report run, abbreviations | – | 2 |
| P1.7 | Launcher + Electron dialogs | ~110 | 0.5 |

MVP definition: an English player can install, log in, create a character,
read every menu, tooltip, item, skill, NPC, monster and map name, every
rejection and server system message, and play by grinding and the assistant.
Quest dialogue still shows Chinese (with English task titles and names).

### Phase 2: dialogue and quests (8-12 days + review)

| # | Work | Units | Days |
|---|---|---:|---:|
| P2.1 | VM records `(template, args)` for `SendMsgTo*`; typed args; edge formatting per recipient (world broadcasts) | 2,940 | 2 |
| P2.2 | Dialogue `Talk`/`Select`/choice tables localized at `S2cDialogueNode` build; speaker via glossary | ~11,600 | 2 |
| P2.3 | Locale-aware `source_dialogue_pages` (word wrap at spaces, same 4-line pages, ASCII 6 px) | – | 1.5 |
| P2.4 | Task log texts (`TaskLifecycleRecord`, `task_query`, objectives), `S2cQuestResult` | ~3,300 | 1.5 |
| P2.5 | Translation run by chapter with conversation context; human review of the main story (70 main quests + 2 chapters) | ~370k hanzi | 2-4 (review) |
| P2.6 | E2E: run the main story driver in `En` and assert no CJK in display fields except player content | – | 1 |

### Phase 3: images, help (5-8 days)

| # | Work | Days |
|---|---|---:|
| P3.1 | OCR pass over the 127 candidate images (scripted, e.g. PaddleOCR on `build-host`) to list images with text and boxes | 0.5 |
| P3.2 | Per-image manifest: mask rect (fill sampled from the band) + label key, drawn at runtime with the game font; per-locale override directory only where masking is impossible | 3 |
| P3.3 | Help sheets and world map: replace with rendered text panels / label overlays | 1.5 |
| P3.4 | ~~Quiz (decision D6)~~: not needed, the quiz was removed on 2026-11-19 | 0 |

### Phase 4: site and distribution (2-3 days)

English pages for `site/` (download, guide, gallery) and `dist/site-template`,
English launcher store text, English release notes.

**Total: about 31-45 engineer-days** for full coverage (the quiz was removed on 2026-11-19);
MVP (P0 + P1) is about 16-22 days.

---

## 5. Risks

| Risk | Mitigation |
|---|---|
| A translated string leaks into logic or saves | Localize at the edge only; identity fields untouched; e2e asserts saves contain no Latin translation; tests compare by ids |
| Placeholder or tag damage breaks rendering | Token protection, QA parity checks, compiler rejects |
| Inconsistent names across 370k hanzi | Glossary first and locked; glossary enforcement check per unit |
| English overflows 800x600 fixed panels | `max_px` budgets, overflow report, abbreviations, tooltips |
| Source data re-exported (task IR regenerated) | Hash-based keys; stale entries fall back to Chinese and are re-queued |
| Culture-bound content (签 fortunes, poems, idioms) | Translate meaning with notes (the quiz was removed, D6) |
| Glyph coverage (song12 has no curly quotes / accents) | QA normalizes to ASCII; optional Latin font (D4) |

---

## 6. Open decisions

| # | Decision | Recommendation |
|---|---|---|
| D1 | Server-side per-recipient localization for server text (recommended) vs client-side catalogue keyed by source hash | Server side; client side only for chrome |
| D2 | Locale scope: per session (client setting) or also stored per account | Per session now; account preference later |
| D3 | Romanization style for names: pinyin (Hangzhou, Zhong Buting) vs translated meaning (Seven Star Cave) vs mixed | Places and people in pinyin, monsters/items/skills/sects by meaning, famous mythic figures by established English (Guanyin, Erlang Shen) |
| D4 | Keep song12 6 px ASCII cells for English, or add a proportional Latin pixel font | Start with song12 (no new asset), evaluate after P1.6 |
| D5 | Can English and Chinese players share one server (world chat mixed, broadcasts per recipient) or separate English server | Share; nothing in the design requires a split |
| D6 | Quiz bank (61k strings, 516k hanzi of Chinese trivia, much of it language-bound) | **Closed 2026-11-19: the quiz (知识问答 / 知识竞赛) was removed for all languages**, together with `data/questions/questions.json`; nothing to translate |
| D7 | Review depth: human review of all dialogue vs main story only | Glossary + UI 100%, main story 100%, side quests sampled |
| D8 | Raise the web JS budget for a JS-side table instead of routing through the facade | Route through the facade; no budget change |
| D9 | Character name rules for English players (Latin names, GBK byte caps) | Allow ASCII names within the existing byte cap; verify uniqueness rules |

---

## 7. Reproducing the counts

The scan scripts used for this document are now `tools/i18n/inventory.py`
(see §8.3; it also writes the per-domain source catalogs):

- data display fields: walk JSON declarations and keep CJK strings by field
  name; read `items/catalogue.fbs` and `skills/catalogue.fbs` with a minimal
  size-prefixed FlatBuffers reader (`ItemCatalogueStorage.items[]`,
  fields `name` = 1, `description` = 18);
- task IR: `op == "dialogue"` (`text`, `speaker`), `op == "choice_prompt"`
  (`choices[].label`), `host_call` string args of `SendMsgToSpc/World/Map`,
  `AddChoice` (0-2), `ChoiceTitle`, `InputValue`;
- code: string literals containing CJK outside comments, split by test
  location and `#[cfg(test)]`, and classified as identity name (exact match
  with a catalogue name), format string, or plain text.

## 决定（2026-11-19）

用户此前授权"所有问题都你来定"，D1–D9 全部按上表建议执行：服务端按玩家翻译；语言按会话；人名地名用拼音、物品怪物技能意译、著名神话人物用通行英文名；先沿用 song12；共用服务器；题库对英文会话关闭或只保留通用题；术语表、菜单、主线 100% 人工复核，支线抽查；不提高网页 JS 预算，翻译表放 facade WASM；英文角色名允许 ASCII（字节上限不变）。

翻译工具（build-host 上的 Gemini）待用户确认具体是哪个服务；第 0 期（基础设施）不依赖它，先做。

---

## 8. Phase 0 implementation (2026-11-19)

Phase 0 (foundations) is implemented. There are no real translations yet:
`data/i18n/en/*.json` holds 13 test strings (6 glossary names, 2 server
messages, 2 Bevy UI strings, 3 web strings). The LLM translation run is a
later step.

### 8.1 What exists

| Piece | Where | Notes |
|---|---|---|
| `Locale` enum + `TextPair` | `schema/protocol/common.fbs` | `Unspecified = 0, ZhCn = 1, En = 2` (the schema rule requires `Unspecified` first). Append-only. |
| Locale at login | `C2sLogin.locale`, `C2sRegister.locale` (`protocol.fbs`, appended) | Absent or `Unspecified` means Chinese, so old clients are unchanged. Any other value is refused with `LoginFail { reason: "unsupported_locale" }` (`session::login_step`). There is no silent fallback. |
| Session locale | `ActiveCharacterSession.locale` (`world.rs`), the `SessionLocale` that `ws::handle_ws` shares with the connection's frame transform | Per connection. Never saved. `PlayerState` and the DB are unchanged. |
| Name table | `S2cCatalogue.display_names:[TextPair]` (`snapshot.fbs`, appended) | Sent only to non-Chinese sessions: item names plus NPC template names that have a glossary entry. Chinese sessions get the same catalogue bytes as before (the field is absent). We chose a name table instead of `display_*` fields on `SnapItemDef`/`NpcView`: identity names stay Chinese in every message, and clients map names only when they display them. |
| Send-boundary hook | `xlqy3_shared::i18n::outbound::localize_frame`, called by the per-frame transform `ws::handle_ws` passes to `engine_net::connection::open` (formerly `ws::ChannelWriter::poll_write`) | Each outbound buffer (it may hold several coalesced frames) is localized for its own recipient. Chinese returns the same buffer untouched. English translates `S2cChat` on the system channel: an exact entry first, then format templates from `server.messages`/`script.messages`. World broadcasts are therefore localized per recipient. |
| `tr!` (server) | `xlqy3_shared::tr!` (`shared/src/i18n/mod.rs`) | `tr!("体力不足")` returns the `&'static str` itself. `tr!("你被『{}』杀死了", name)` is `format!`. Both mark the Chinese literal as the `server.messages` key, and logic, saves and comparisons see the Chinese text. `tr!(in locale; "...", args)` localizes immediately for a known locale. The arguments are recovered from the Chinese output and placed into the English template (`i18n_text::match_template` / `render_template`). Wrapped so far: the jump refusal 体力不足 and the death notice 你被『{}』杀死了. |
| Client core | `xlqy_core::i18n` (`client/crates/core/src/i18n/`) | Contents: `Locale`; `tr`/`tr_ui`/`tr_format` for the `ui.client` and `ui.web` domains; `DisplayNames`; the process name table (`install_display_names`/`display_name`); a missing counter. Bevy uses it for item hint titles (`item_hint/head.rs`), NPC overhead names (`game_render/actors/name_label.rs`) and one `tr_ui("确定")`. The web facade keeps its own `DisplayNames` per `WebClient` and uses it for bag, equipment and warehouse rows and for NPC lists. |
| Wire | `xlqy_wire::i18n_link` | `encode_login_localized`/`encode_register_localized`; `display_names_of_frame`. Every decoded catalogue replaces the process name table (a hook in `decode.rs`). The legacy `encode_login`/`encode_register` still send no locale. |
| Locale choice | Launcher `界面语言 / Language` select (`settings.rs` key `locale=zh\|en`, fails closed) → `--locale=` → Electron (`mode.js` `pageLocale`, also `XLQY_LOCALE`) → page `?locale=` → Bevy `runtime/locale_pref.rs` (remembered in `localStorage` `xlqy.locale`; native builds read `XLQY_LOCALE`). Web: login-page `中文 / English` toggle (`web-companion/src/platform/locale_pref.ts`, `localStorage` `xlqy.locale`), `facade.set_locale/locale/t` | If nothing is chosen, the language is Chinese. Defaulting from the OS or browser language is left for Phase 1, when English actually exists. |
| Catalog compiler | `build_support/i18n_catalog.rs` + `i18n_text.rs` | Run by `server/crates/shared/build.rs` (server domains) and `client/crates/core/build.rs` (`ui.*`). It writes sorted static Rust tables to `OUT_DIR`, which replace the `en.fbs` pack from §3.4. There is no runtime file to load or corrupt, and no JSON at runtime or on the wire, so the runtime JSON ratchet is unchanged. |
| Extractor + status | `tools/i18n/inventory.py`, `status.py`, `code_scan.py`, `i18n_common.py` | See §8.3. |
| Literal ratchet | `build_support/i18n_literals.rs`, `server/crates/server/tests/i18n_literal_ratchet.rs`, `client/tests/i18n_literal_ratchet.rs`, `data/i18n/literal_allowlist/{server,client}.tsv` | See §8.4. |

Validation (fail closed, the build aborts) rejects:
- an unknown `schema_version`, locale, domain, status or glossary `kind`
- an unknown or missing field, a domain that does not match the file name, or a duplicate key
- a `source_sha256` that is not the SHA-256 of `source`
- a placeholder or tag multiset mismatch (`{}`, `{name}`, `${x}`, `%s`, `<color=…>`, `</color>`, `<BR>`)
- target characters outside printable ASCII plus `\n` (this also rejects leftover CJK)
- a source with two adjacent capturing placeholders, which could not be matched back

A missing or outdated entry is not an error. An entry is outdated when its
recorded source differs from the current text. Either way, the Chinese
source is shown and `i18n::missing_total(domain)` (server) or
`xlqy_core::i18n::missing_total()` (client) counts it.

### 8.2 Catalog format

`data/i18n/en/<domain>.json`:

```json
{"schema_version": 1, "locale": "en", "domain": "glossary",
 "entries": [{"key": "金创药", "source": "金创药", "source_sha256": "<hex>",
              "target": "Wound Salve", "status": "reviewed", "kind": "item"}]}
```

- `key` is the source text for source-keyed domains (UI strings, server and
  script messages, glossary). For other domains it is a stable id, for
  example `item:<name>` in `items.description`.
- Optional fields: `kind` (required in `glossary`), `note`, `model`,
  `prompt_version`, `checks`, and a top-level `glossary_version`.
- `status`: `machine`, `reviewed` or `locked`.

### 8.3 Running the extractor, compiler and status report

```sh
# Inventory: prints the per-domain counts. --write regenerates
# data/i18n/source/units.<domain>.json and summary.tsv (deterministic).
uv run tools/i18n/inventory.py --write

# Coverage per domain: translated / stale / orphan / missing.
uv run tools/i18n/status.py --locale en

# Compile + validate: any build of the server or a client does it.
cd server && CARGO_INCREMENTAL=0 cargo check --release -p xlqy3-shared
cd client && CARGO_INCREMENTAL=0 cargo check --release -p xlqy-core
# Validator unit tests:
cd server && cargo test --release -p xlqy3-shared --test i18n_catalog

# Tool tests:
uv run --with pytest pytest tools/tests/test_i18n_tools.py
```

Each unit in `units.<domain>.json` has these fields:
- `key`, `source`, `source_sha256`
- `placeholders`, the protected tokens
- `max_px`: the UI width budget where it is known. Today that is only
  `AddChoice` columns (20 GBK bytes = 120 px) and `ChoiceTitle` (50 bytes =
  300 px). Bevy panel rect widths come in P1.6.
- `context`: the domain; up to 3 `where` locations (`file:line`,
  `task_ir:<script>`, `dialogues/maps/<file>#<node>`); `occurrences`; and up
  to 3 each of `kinds`, `fields` and `speakers`.

Code literals that exactly match a glossary name are identity keys and do
not become units. Literals already wrapped are recorded with `fields: ["tr"]`.

Inventory on 2026-11-19 (Phase 0 checkout):

| Domain | Units | Hanzi |
|---|---:|---:|
| glossary (items, NPCs incl. dialogue speakers, monsters, pets, maps, skills, task titles) | 4,736 | 17,494 |
| ui.client (Bevy + client crates) | 1,359 | 7,438 |
| ui.web | 327 | 1,372 |
| ui.launcher (launcher + Electron) | 105 | 977 |
| server.messages | 1,404 | 9,735 |
| items.description (keyed per item) | 2,114 | 14,174 |
| skills.description | 220 | 2,237 |
| tasks.text | 2,958 | 65,688 |
| dialogue | 9,496 | 220,463 |
| dialogue.choices | 1,560 | 13,517 |
| script.messages | 2,978 | 37,615 |
| script.choice_tables | 1,178 | 4,656 |
| misc | 1,058 | 4,286 |
| **Total written** | **29,493** | **399,652** |

Other counts:
- 1,312 code literals are identity keys.
- 6 literals are already wrapped.
- `status.py`: 13 of 29,493 units are translated (0.04%).

The per-domain counts are higher than §1.2 because units here are not
deduplicated across domains. The same string can appear in two domains, for
example a speaker name in both `glossary` and `dialogue`.

### 8.4 Literal ratchet

`i18n_literal_ratchet` (server and client) scans production Rust:
- included: `server/crates/{server,shared}/src`, `client/src`, and
  `client/crates/{core,app,wire,web-facade}/src`
- skipped: comments, `tests/`, `tests.rs`, `*_tests.rs`, and `#[cfg(test)]`
  items

A CJK literal that is not the key argument of `tr!`/`tr`/`tr_ui`/`tr_format`/
`localize_template` must be listed in
`data/i18n/literal_allowlist/<area>.tsv` (`file`, count, literal). A new or
grown literal fails the test, and so does a listed literal that disappeared,
so the list only ever shrinks in review. After wrapping strings, regenerate
the list with:

```sh
cd server && XLQY_I18N_BLESS=1 cargo test --release -p xlqy3-server --test i18n_literal_ratchet
cd client && XLQY_I18N_BLESS=1 cargo test --release --test i18n_literal_ratchet
```

Initial lists:
- server: 2,080 (file, literal) pairs, 2,972 occurrences
- client: 2,083 pairs, 2,340 occurrences

The lists include identity keys (item, NPC and map names, task variables)
on purpose: rule 4 of §2 treats a bare literal as a key until reviewed.

### 8.5 Tests

| What | Where |
|---|---|
| Locale wire round trip, absent = Chinese, unknown value kept raw for refusal | `server/crates/shared/tests/locale_wire.rs`, `client/crates/wire/src/i18n_link.rs` |
| Validator failures (version, missing/unknown field, domain, hash, placeholders, tags, non-ASCII, CJK residue, duplicates, status, glossary kind, adjacent placeholders), checked-in catalogs valid, SHA-256, template match | `server/crates/shared/tests/i18n_catalog.rs` |
| Lookup, fallback and counter, outdated entry, `tr!` forms, system text, name table, send hook (Chinese passthrough, English translation of coalesced frames, player chat untouched, truncated buffers untouched) | `server/crates/shared/src/i18n/tests.rs` |
| Chinese catalogue byte-identical, English name table, identity names kept | `server/crates/server/src/snapshot/i18n_catalogue_tests.rs` |
| End to end over the WebSocket server: an English session sees `Wound Salve`/`Old Chen` and `Not enough stamina.`; a Chinese session sees 体力不足 and no name table; both save identical state with no English text; an unknown locale is refused | `server/crates/server/src/ws/i18n_ws_tests.rs` |
| Client `tr`, fallback counter, locale codes, `DisplayNames` | `client/crates/core/src/i18n/tests.rs` |
| Web facade: locale in the login frame; English names in bag rows and NPC lists while commands keep Chinese identities | `client/crates/web-facade/src/game/tests/i18n_tests.rs` |
| Bevy locale preference resolution | `client/src/runtime/locale_pref.rs` |
| Web page toggle, remembered choice, real-WASM `t()` | `web-companion/test/ui_pregame.test.tsx`, `facade_wasm.test.ts` |
| Electron `--locale`, launcher settings key | `desktop/electron/mode.test.js`, `launcher/crates/xlqy-launcher-core/src/settings.rs` |
| Literal ratchets, inventory/status tools | see §8.3, §8.4 |

### 8.6 Deferred to Phase 1

- `C2sSetLocale` (in-game language switch). Today the locale is fixed at
  login, so switching means logging in again.
- Defaulting the locale from the OS or browser language.
- `display_description` and skill names.
- Typed script arguments (P2.1).
- Locale-aware dialogue page layout (P2.3).
- `max_px` from Bevy layout constants.
- An ESLint rule for CJK literals in TSX outside `t()`.
- `data/i18n/coverage.json` (the complete-domain ratchet).

---

## 9. Phase 1 implementation (2026-11-19)

Phase 1 (MVP) translated the UI, server message, description and misc
domains with the LLM pipeline and wired them into the server, the Bevy
client, the web companion, the launcher and the Electron shell. All
translations are `machine` status: human review (D7) is still open.

### 9.1 Translation pipeline (`tools/i18n/llm/translate_domain.py`)

```sh
uv run python tools/i18n/llm/translate_domain.py --domain ui.client [--domain ...] \
    [--concurrency 2] [--review-rate 0.1] [--budgets data/i18n/work/layout/budgets.json]
```

- One request per batch of 30-40 distinct sources, grouped by context
  (file / module of the first `where`). Each unit carries its code line, its
  fields/kinds and, with `--budgets`, `max_chars`.
- Each batch gets the glossary terms found in its sources (longest match
  first): locked names of `data/i18n/en/glossary.json` plus the core
  vocabulary of the glossary work file. Two-character names that are
  everyday words in the sources (`需要`, `任务` as a map or skill name) are
  left out.
- Placeholders and tags are sent as `⟦n⟧` and restored; leading/trailing
  whitespace is restored mechanically.
- Validation: token parity, printable ASCII only, no CJK, non-empty, width
  budget. Failures are re-asked with the errors (3 attempts). Glossary use
  is a soft check (`qa-warning`).
- The configured LLM proxy sometimes answers a prompt with a refusal-like text ("I
  encountered an error ..."). A failing batch is split in halves down to
  single units; a unit that still fails is left out and shown in Chinese.
- Review: `gemini-3-pro-preview` on a deterministic 10% sample plus every
  unit with a QA warning. Valid fixes are applied (`llm-review-fixed`),
  flags are recorded (`flagged`). The review prompt forbids adding or
  removing final periods and forcing glossary words onto ordinary vocabulary.
- Units the model marks `skip` (asset paths, internal ids, validation
  errors) and units with adjacent placeholders are not exported.
- Export: `data/i18n/en/<domain>.json`; `reviewed`/`locked` entries are never
  overwritten. Work data per domain (stats, skips, failures, QA warnings,
  review changes and flags): `data/i18n/work/domains/<domain>.json`.
- Cache: `~/.cache/xlqy-i18n/domain-cache.sqlite`, keyed by source + context
  group (+ width budget), domain, prompt version + glossary version, model.

### 9.2 Wiring

| Area | What changed |
|---|---|
| Server | `tools/i18n/wrap_literals.py --area server` marked 1,328 user-facing literals with `tr!` (a pure marker: Chinese output is unchanged). Identity uses (compared, matched, looked up, `const`) and log/error macros were left bare. The send boundary now also localizes the Chinese `reason` of 12 result/rejection frames (`outbound::REASON_FRAMES`; English reason codes are left for the clients). Template matching tries the most specific template first and never uses templates with fewer than two literal hanzi. |
| Catalogue | English sessions get item descriptions (`items.description`, key `item:<name>`) and skill descriptions in place in `SnapItemDef.description` / `SnapSkillDef.description` (pure display fields), and skill names in `display_names`. `display_name` falls back from the glossary to `misc` names. Chinese catalogues are byte-identical. |
| Bevy client and client crates | `xlqy_core::tr!` (`tr_ui` / `tr_format` in the process UI locale; `tr!(fmt "...{x}...")` for inline captures). The wrapper marked 1,245 literals (windows, buttons, tooltips, assistant pages, `action_feedback` wording, item hints). Labels that are also keys (window names, social menu labels, guild actions) are translated at the display site. In English, feedback wording passes server sentences through (codes have no spaces). |
| Web facade | `tf(source, values)` (templates with `${...}`), and the page language also sets the client-core UI locale (thread-local, one page is one WASM thread). |
| Web companion | `src/app/i18n.ts` `t()` / `tf()` backed by the facade (no tables in JS). `tools/i18n/wrap_web_literals.py` wrapped JSX text, attributes, literals and simple templates in 37 files. Module-level constant arrays (evaluated before the facade exists) are still Chinese. |
| Launcher / Electron | `tools/i18n/export_shell_tables.py` compiles `ui.launcher` into `launcher/ui/i18n.js` and `desktop/electron/i18n.js` (generated scripts with the table and the template matcher). The launcher page translates its static text (`data-i18n`) and every Rust message it shows; Electron translates its dialogs and window title. Native Windows uninstall message boxes are still Chinese. |
| Fix | `i18n_text::tag_len` read a 16-byte window that could end inside a hanzi, so `</color>和` was not seen as a tag. |

### 9.3 Layout pass

`tools/i18n/layout_budgets.py` pairs every `tr!` literal of the Bevy UI with
the nearest fixed rectangle in the code (`rect(x, y, w, h)` or a 4-number
tuple), measures the English with song12 metrics (6 px ASCII cells) and
writes `data/i18n/work/layout/budgets.json`: all budgets and the slots whose
English overflows while the Chinese fits. The overflowing sources were
re-translated with `--budgets` (a `max_chars` limit). The assistant window
test (`screen_ui/assistant/i18n_en_tests.rs`) renders every tab in English
and reports text wider than its node with the real glyph table.

### 9.4 Coverage after Phase 1

`uv run tools/i18n/status.py` (machine translations, not yet human reviewed):

| Domain | Units | Translated | Coverage | Not exported |
|---|---:|---:|---:|---|
| ui.client | 1,348 | 1,310 | 97.2% | 34 marked not player text, 3 without Chinese, 1 failed |
| ui.web | 409 | 405 | 99.0% | 2 without Chinese, 2 failed |
| ui.launcher | 107 | 104 | 97.2% | 1 skip, 2 failed (proxy refusals) |
| server.messages | 1,389 | 1,231 | 88.6% | 141 internal (paths, ids, validation errors), 17 adjacent placeholders or paths |
| items.description | 2,114 | 2,114 | 100% | – |
| skills.description | 220 | 220 | 100% | – |
| misc | 1,058 | 1,046 | 98.9% | 12 internal notes |
| glossary | 4,736 | 4,736 | 100% | (Phase 0) |

Quest dialogue, task texts and script messages (Phase 2) are 0%.
Literal ratchets after wrapping: server 2,080 → 859 (file, literal) pairs,
client 2,083 → 889.

The runs used about 650 proxy calls (bulk, review, width re-asks and
retries of refused prompts), about 2.5 hours of cumulative call time and
1.5 hours of wall time; a rerun with a warm cache is nearly free.

### 9.5 Open after Phase 1

- Human review of every `machine` entry (D7); the work files list QA
  warnings, review changes and flags per domain.
- Labels in `const` tables and module-level TS arrays stay Chinese unless
  translated at their display site (the literal allowlists list them);
  window names used as keys need display-site `tr_ui`.
- Width budgets come from a code heuristic (113 slots). Remaining
  overflows: 1 by the static check (`完成任务：{}/{}`), 10 in the 仙侣助手
  window render test (long filter checkbox labels, the 谪仙露 exchange
  option, item list columns 五行/耐久).
- Launcher: the native Windows uninstall dialogs and window title; the
  Electron window title (`仙侣奇缘` is a glossary key without a UI entry).
- Chinese names inside English client messages (`需要{n}级{skill}`) are
  not passed through `display_name` yet.

---

## 10. Phase 2 implementation (2026-11-19)

Phase 2 translated dialogue, quest and script text with the LLM pipeline
and localizes it per recipient at the send boundary. All entries are
`machine` status; the main story was reviewed 100% by the review model,
human review (D7) is still open.

### 10.1 Translation run

```sh
uv run python tools/i18n/llm/translate_domain.py --domain script.messages \
    --domain script.choice_tables --domain dialogue.choices --domain tasks.text \
    --domain dialogue --review-main-story --concurrency 3 \
    --budgets data/i18n/work/layout/dialogue_choice_budgets.json
```

- Batches follow the conversation: units of the talk/task script domains
  are grouped by script (`task_ir:talk\<map>\<npc>.txt`; the kmscript export
  `data/dialogues/maps/**` maps to the same group) and ordered by their
  instruction index in `task_ir.json`, so each batch reads as one NPC
  conversation with its speakers. The dialogue style guide asks for a
  consistent voice per NPC and treats `主角` as the player.
- `--review-main-story` reviews every unit of the main story with
  `gemini-3-pro-preview`: the talk scripts of every NPC and task script named
  in `data/tasks/main_story_e2e_catalogue.json` and every text of the 70
  main-story task presentations (2,390 units). Side content keeps the 10%
  deterministic sample plus every unit with a QA warning.
- A batch whose replies keep breaking the JSON array is now split like a
  refused one (40 reward texts of `tasks.text` failed that way in the first
  pass).
- Choice rows are one 20 px line of 310 px (51 song12 cells):
  `data/i18n/work/layout/dialogue_choice_budgets.json` gives the 473
  options whose first English was longer a `max_chars` of 51; 9 remain over
  (long poem answers of the riddle NPCs) and are shown wider.
- Proxy use: 1,015 calls (about 2 hours of cumulative call time, 50 minutes
  wall time) at concurrency 3; 26 transport retries (HTTP 503).

### 10.2 Coverage (`uv run tools/i18n/status.py`)

| Domain | Units | Translated | Reviewed by model (main story) | Changed in review | Flagged |
|---|---:|---:|---:|---:|---:|
| dialogue | 9,496 | 9,496 (100%) | 2,965 (1,860) | 319 | 150 |
| dialogue.choices | 1,560 | 1,558 (99.9%) | 331 (159) | 57 | 33 |
| tasks.text | 2,958 | 2,956 (99.9%) | 734 (287) | 119 | 52 |
| script.messages | 2,978 | 2,978 (100%) | 451 (65) | 77 | 41 |
| script.choice_tables | 1,178 | 1,178 (100%) | 298 (19) | 101 | 35 |

Left Chinese (listed in `data/i18n/work/domains/<domain>.json`):
- `dialogue.choices`: 2 asset paths (`\Head\城镇\特色\004.img`,
  `\Head\正派\掌门\002.img`) that the source puts in an option list.
- `tasks.text`: 2 reward texts with a broken source tag
  (`<color=10,250,200>仙币：400<BR经验：30000<BR>声望：1` and the 40000
  variant); the token check cannot keep `<BR经验` intact.

All domains together: 29,332 of 29,551 units (99.3%).

### 10.3 Wiring

| Area | What changed |
|---|---|
| Send boundary | `outbound::DISPLAY_FRAMES` (`S2cDialogueNode`, `S2cTaskSnapshot`, `S2cQuestResult`) are decoded, localized by `i18n::dialogue::localize_message` and re-encoded only when a text changed. Chinese sessions return before decoding (byte-identical). |
| Dialogue node | `text`: exact entry of `dialogue`, `script.choice_tables`, `dialogue.choices`, `server.messages`, `script.messages`, then a glossary name, then a server/script template. Choice `label` and table `columns` the same way (alignment spaces kept). `speaker` stays the Chinese identity; `presentation.speaker_text` becomes `Name:` (NPC names from the glossary, the player's own name for `主角`). `node_id`, choice `id` and `source_ordinal` never change, so the VM, the clients and the assistant quest mode (which matches Chinese labels server side) are unaffected. |
| Pages | `english_dialogue_pages`: song12 6 px ASCII cells, the same 310/422 px widths (51/70 cells), 4 lines per page, word wrap at spaces (longer words are broken), `<BR>`/`\n` breaks, `<color=…>` colours on the glyphs, byte offsets into the English text. Untranslated lines keep their Chinese pages. |
| Quest log | `TaskLifecycleRecord.task_type/requirement_text/description/reward_text` from `tasks.text`; `failure_reason` as a system text. `id`, `title`, `npc_names` and objective targets stay Chinese (the client compares titles with 任务查询 rows and finds NPCs by name). |
| Name table | The English login catalogue also carries the 任务查询 NPC/task names and every glossary task title. The Bevy task window shows titles, step NPCs, NPC links and objective targets through `display_name`; the 任务查询 list does the same for its NPC and task columns. |
| Web | The dialogue view shows the localized `speaker_text` for English sessions. |
| Script messages | `SendMsgTo*` texts match `script.messages` exactly or as `%s` templates. `%s` of `SendMsgToWorld` is the acting player's name and is never substituted. |
| Argument names | Values captured from `server.messages` templates that are glossary names of kind item, monster, map, skill, pet or task (or `misc` names) are shown in English (`获得物品: 魔魄 ×1` becomes `Received item: <English name> x1.`). NPC person names are left alone because a player may carry the same name (`你被『王五』杀死了`). |

### 10.4 Tests

| What | Where |
|---|---|
| Word wrap, 51/70 cells, 4 lines, page offsets, colours and `<BR>`, long words; node text/choices/speaker/pages; protagonist name; table columns; Chinese byte-identical; display frames round trip; quest log and quest result; template argument names; player-name arguments untouched; untranslated lines counted | `server/crates/shared/src/i18n/phase2_tests.rs` |
| Session level over the real scripts: 荒原护法 (华大猛) in English: multi-page English conversation, the offer accepted by its source choice id, English quest log texts, kill credit, completion; the same run in Chinese is byte-identical on the wire; a 骷髅战将 death-script kill delivers the English item notice through `advance_combat_reward` | `server/crates/server/src/session/main_story_driver_tests/english_session_tests.rs` |

### 10.5 Open after Phase 2

- Human review of the `machine` entries (the work files list QA warnings,
  review changes and 311 review flags), especially riddle/poem answers
  and 签 fortunes.
- Choice rows longer than 51 cells (9) and the two-column `AddChoice`
  tables (20-byte columns) are not re-laid out for English.
- `S2cQuestResult.npc_name` and `S2cTaskPanel.value` are not localized.
  (Done or settled in §12: the NPC name is localized, the panel value is an
  identity; choice rows, tables, the web quest window and `C2sSetLocale`
  too.)
- The web companion has no quest window yet, so only Bevy uses the task
  title name table.

---

## 11. 第 3 期实现：图片里的中文（2026-11-19）

英文会话里，所有带烧录中文的界面图片换成英文变体：原文字用周围像素填平，
再用 song12 点阵字写上英文（窗口标题、标签、角色创建、世界地图），或者只填平、
由客户端用 song12 画英文（三张帮助页）。中文会话不经过新代码，像素不变。

### 11.1 清点（OCR）

| 范围 | 扫描 | 有识别结果 | 结论 |
|---|---:|---:|---|
| `assets/ui/**`（去掉头像、立绘、英雄帧、数字、光标、点击标记、字体） | 242 张（动画特效只取第 0 帧） | 65 张，其中 38 张识别出中文 | **31 张真有文字，191 个标签**，全部处理 |
| 物品图标 `assets/items`、技能图标 `assets/skills/*_icon` | 1,311 张 | 27 张（14 张是单字低置信度 ≤ 0.5） | 像素画误识别，没有可读文字，不处理 |

- 工具：`tools/i18n/images/ocr_ui_images.py`。**配置的 Gemini 代理不接收图片**：
  它的后端驱动 Gemini 网页（响应头 `x-backend: browser_arm_*`），`inlineData` /
  `inline_data` 两种写法共试了 9 次，全部回答"没有附图"，有时把提示词截在第一个换行。
  所以 OCR 改用 macOS Vision（`VNRecognizeTextRequest`，zh-Hans + en-US，accurate，
  关闭语言纠正）：每张图在深色和浅色底上各识别一次，原尺寸和最近邻放大各一次，
  重叠框取置信度高的。结果是工作数据 `data/i18n/work/images/ocr.json`、`ocr_icons.json`。
- 人工校对：`tools/i18n/images/spec.py` 列出 31 张图的每个标签（中文按上下文改正了
  识别错字，例如 `住务记录`→`任务记录`、`任务IC查询`→`任务NPC查询`、`法动值`→`法力值`，
  地图地名按词表核对），以及没有处理的图片和原因（`LEFT`）。
- 按钮：`button-*`、`*-button`、`task_action_button` 等都没有烧录文字，按钮上的字
  一直是客户端画的（第 1 期已翻译）。18 个 HUD 按钮是图标。

### 11.2 声明 `data/i18n/images/en.json`

由 `build_ui_image_i18n.py` 生成，`schema_version: 1`、`format: xlqy-ui-image-i18n`、
`locale: en`。每张图：`source`/`variant`（相对 `assets/`，变体固定为
`ui/i18n/en/<原路径>`）、两者的 SHA-256、宽高、`render`（`baked`/`runtime`）、`group`、
`labels`。每个标签：`zh`、`en`、`kind`（title/label/paragraph/map_label/map_region）、
`box`（贴合字形的框）、`slot`（英文可用区域）、`clean_rect`（被填平的矩形）、`fill`
（填充方法）、`align`、`color`、`max_chars`、`origin`（译文来源）、`status`，段落另有
`line_height`，`baked` 标签另有 `text_origin`。`left` 列出未处理的图片和原因。

客户端构建时由 `build_support/ui_image_i18n.rs` 校验并编译成静态表
（`OUT_DIR/ui_image_i18n_en.rs`），不随客户端发布任何 JSON，也没有服务端点提供它。
校验失败即构建失败：未知版本/格式/语言/字段/取值，源不在 `ui/` 下，变体路径不对或
文件不存在，框超出图片，英文为空或不是可打印 ASCII，单行英文宽于 `slot`，`baked`
标签缺 `text_origin`，重复的源。

### 11.3 生成英文变体

```sh
uv run --with numpy --with opencv-python-headless --with pillow \
    python tools/i18n/images/build_ui_image_i18n.py            # 生成（需要时调用代理翻译）
uv run --with numpy --with opencv-python-headless --with pillow \
    python tools/i18n/images/build_ui_image_i18n.py --check    # 重新生成并比较，不一致则失败
uv run --with pyobjc-framework-Vision --with pillow --with numpy \
    python tools/i18n/images/verify_variants.py                # macOS：OCR 复查变体
```

1. **贴框**：OCR 框外一圈像素的中位色作背景，框内（各放宽 2 px）与背景差 > 60 的
   像素的外接矩形就是字形框。
2. **英文区域**：字形框向左右扩到"平整"的背景为止（每列都接近背景色或接近字形旁边
   那一列，能覆盖竖向渐变的标题栏），不越过相邻标签。标题最多各扩 60 px，标签 40 px；
   带数值的标签默认右对齐、只向左扩（数值画在标签右边）；地图（`free`）允许盖住
   地图画面，只避开别的地名。
3. **译文**：先用现有词条（`ui.client`、`glossary`、`misc`、`ui.web`、
   `server.messages`、`script.choice_tables`）中放得下的；地名用词表名，放不下依次
   试 `Mt. X`、去掉 Mountain/City/Lake 等通名；其余走代理（纯文本，
   `gemini-3-flash-preview`，提示词版本 `ui-image-labels-v1`）并给出字数上限，校验
   ASCII、song12 字形覆盖、长度，最多 4 轮。25 条在 `spec.py` 里人工定稿
   （`status: reviewed`，如职业 `Sch. M`/`Tao. F`/`Bud. M`，与服务端的
   Scholar/Taoist/Buddhist 一致；五行 `Metal/Wood/Water/Fire/Earth`）。
   来源统计：LLM 109、现有词条 41、地名 16、人工 25。缓存在
   `data/i18n/work/images/translations.json`。
4. **填平**（不生成新画面）：`clean_rect` = 字形框外扩 1 px（盖住描边）。两种确定性
   方法取边界二阶差最小的：逐列在上下两行之间线性插值（适合竖向渐变的标题栏，97 个）
   或 OpenCV Telea 修补（94 个）。
5. **写英文**（`baked`）：song12 图集 `assets/ui/dialogue/font/song12.png` 的 ASCII
   字形（6 px 一格），描边与客户端 `source_text::paint` 相同（上下左右全黑、四角半黑）。
   字色取前景像素两类中离背景远的一类（面板统一是米色 `#e1d6b8` 左右）；地图上地名
   用白色、区域名用浅金色（地图底图太花，取样颜色不稳定）。字形中心对齐原中文的中线。

`verify_variants.py`（2026-11-19）：31 张全部通过——清除区域里没有再识别出中文
（置信度 ≥ 0.5），清除区和英文区以外的像素与原图完全相同。英文回读是参考值
（Vision 读 6 px 点阵字不稳），面板标签 23/27、地图 25/30 等，报告在
`data/i18n/work/images/verify.json`。

### 11.4 客户端接入

- `client/src/screen_ui/image_locale.rs`：`LocalizedUiTextureLoader` 是一个 egui
  纹理加载器，装在默认加载器前面（`root.rs`，与其它加载器一起安装）。界面语言为英文
  且 URI 中 `assets/` 之后的路径在表里时，它请求变体的 URI（同一前缀：网页的
  `xlqy://static/...` 包流、原生的包或 HTTP 源），否则返回 `NotSupported`，由 egui
  照旧加载原图——中文路径没有任何改动。内部缓存按变体 URI，切换语言不会显示另一种
  语言的旧纹理。所有画面板/按钮的 113 处调用点都不用改。
- 按需加载：变体只在英文会话第一次画到这张图时才请求，经过同一个流（内存缓存、合并、
  IndexedDB、重试）。中文会话不会请求任何 `ui/i18n/` 文件。`export_web_assets.py`
  导出时会把 `assets/ui/i18n/en/` 一并写进类型化内容索引（`content-index.bin`，按目录
  的摘要），不需要改索引格式。
- 网页伴侣（`web-companion`）不显示这些图片，无需改动。

### 11.5 帮助页（运行时文字）

`help-interface`、`help-keyboard`、`help-wuxing` 是 `runtime`：变体只填平文字，
`hud/popups.rs` 画完图后调用 `image_locale::paint_runtime_labels`，用 song12 点阵字
在原位置画英文（`help-wuxing` 的三段说明按 6 px 一格自动换行，行距 20 px），并把每行
记进界面追踪（`UiPaintTrace::Text`，role `image-label`）。图示里的短标签（键位说明、
五行图、装备图）留在原处。

### 11.6 世界地图

`panel-world-map` 的 30 个地名（22 个地名、东南西北、8 个大区）烧进变体。地名优先用
词表名（`Hangzhou`、`Wudang Mountain`、`Mt. Tai`、`Dongting` …），放不下时去掉通名。

### 11.7 测试

| 内容 | 位置 |
|---|---|
| 声明校验：现有文件有效；源/变体 SHA-256 与文件一致；未知版本、未知字段、变体缺失、变体路径不对、英文超宽、非 ASCII、缺 `text_origin`、重复源、框越界都被拒绝；生成表每图一项 | `client/tests/ui_image_i18n_declaration.rs` |
| URI 映射（英文→变体、中文不变、无文字的图不变、HTTP 源、变体不再二次映射）；装好的加载器在英文界面请求变体、在中文界面请求原图；中文时加载器拒绝（egui 照原样画） | `client/src/screen_ui/image_locale_tests.rs` |
| 渲染：道具装备窗口标题在英文变体中以 song12 字形、标题颜色画出 `Items & Equip`，原中文所在的标题栏像素已被替换；所有变体在标签区域以外与原图逐像素相同；尺寸一致；帮助页英文行都在图内；换行规则 | 同上 |
| 工具：song12 字格、换行（与 Rust 同例）、字色聚类、渐变填平、区域扩展、地名缩写、spec 与声明一致 | `tools/tests/test_ui_image_i18n.py` |

### 11.8 未处理 / 后续

- `game-hud/button-guild` 两帧上的"帮"字（11 px 宽的图标字，提示文字已翻译）。
- `session/login-background-generated.png`：2026-11-19 起换成 Codex 重新生成的无文字背景
  （去掉了"健康游戏忠告"与巅峰游戏标志，OCR 无读数），中英文共用同一张图，不需要英文变体。
  原图仍在 git 历史与 `session/login-background.jpg`（`/face/登录游戏.jpg`）中。
- `help-interface` 底部两排 HUD 按钮说明（状态 装备 任务 帮派 PK 坐骑 动作 宠物 设置 /
  技能 生活 组队 好友 交易 交互 帮助 召唤 退出，共 18 个，每个约 25 px）：无法可靠
  分出每个字形框，暂保留中文。
- 所有译文都需要人工审校（状态 `machine` 的 166 条）；缩写多（面板标签只有 4–6 格）。
- 若以后改用比例字体（D4），需要重新生成变体（`--check` 会报不一致）。

## 12. English follow-ups (2026-11-19)

This closes the open items of §9.5 and §10.5 except human review (D7) and
the text baked into UI images (Phase 3, done separately).

### 12.1 In-game language switch (`C2sSetLocale`)

| Piece | What |
|---|---|
| Schema | `table C2sSetLocale { locale: Locale; }` (`protocol.fbs`), appended to `AnyC2s` (`wrapper.fbs`). Append-only. |
| Server | The transport writer localizes each frame with a shared `xlqy3_shared::i18n::SessionLocale` (an atomic per connection) instead of a fixed value. `ws/set_locale.rs` handles the message on the transport loop: it resolves the value like the login locale (an unknown value is refused and the session keeps its language), sets the handle and the session's `locale`, and re-sends the localized catalogue (name table, item/skill descriptions), the task snapshot and an open dialogue node. Every later frame is localized for the new language at the send boundary. Game state, saves and identities are unchanged. |
| Bevy | 系统设置 window: `中文` / `English` buttons (each language named in itself) → `UiEvent::SetLocale` → `ServerAction::SetLocale` → `runtime::locale_pref::choose`: the UI language changes at once (immediate-mode UI, every label is looked up per frame), the choice is remembered (`localStorage` `xlqy.locale`) and `ClientCommand::SetLocale` goes to the server. |
| Web | The language switch (`ui/shell/LanguageSwitch.tsx`) is on the login page and on the 人物 page. `WebClient::set_locale` queues `C2sSetLocale` when in game; before login the choice goes with the login as before. |

### 12.2 Default language

Nothing chosen means the system / browser language: Chinese for `zh*`, English otherwise.

| Client | Order |
|---|---|
| Bevy page (Electron, browser) | `?locale=` argument > remembered choice > `navigator.language` (Electron takes it from the OS) |
| Native development build | `XLQY_LOCALE` > `LC_ALL` / `LC_MESSAGES` / `LANG` |
| Web companion | remembered choice > `navigator.language` (`systemLocale`, `platform/locale_pref.ts`) |
| Launcher | `Settings.locale` is now `Option<String>`: `None` until the player picks one in 界面语言 (files without the key stay `None`). The page shows the system language then, and the game gets no `--locale`, so an in-game choice is kept across starts. An explicit launcher choice is passed and wins at each start. |
| Electron dialogs and window title | launcher choice, else `app.getLocale()` |

### 12.3 Quest display fields

- `S2cQuestResult.npc_name` goes through the glossary at the send boundary
  (display only; nothing sends it back). Item names stay identities.
- `S2cTaskPanel.value` is **not** display text: it is the shop catalogue id
  the client sends back in `OpenShop`. It stays as it is (test
  `task_panel_value_is_an_identity_and_never_localized`). The other
  `S2cTaskSnapshot` tables (`variables`, `source_logs`, `strings`,
  `timers`, counts) are script state, not display text.
- The English name table now also carries the 112 glossary map names
  (route and travel messages, map menus).

### 12.4 Layout

- Compact choice rows: the 7 options whose English was wider than the
  51-cell row were shortened by hand (`locked`, note "hand-shortened"); the
  two others in §10.1 were only over because the old count included colour
  tags. `every_english_dialogue_choice_fits_the_51_cell_choice_row` keeps
  the whole `dialogue.choices` catalog within 51 visible cells.
- `AddChoice` tables (`KmChoice`, Bevy `screen_ui/dialogue/table.rs`): a row
  wider than the 245 px list wraps at word boundaries onto further 14 px
  lines; every line of a row selects it and the list box scrolls by line.
  Chinese rows fit one line, so the Chinese layout is unchanged. The web
  dialogue renders rows as wrapping buttons already.
- Static budget check (`layout_budgets.py`): 0 overflows (`完成任务：{}/{}`
  is `Done: {}/{}`).
- Labels that did not fit or failed: `效率保护` is `Random` (the option
  turns on random intervals; the 65 px checkbox holds 8 cells), `　新：{}`
  (full-width indent the pipeline cannot keep as ASCII) is `  New: {}`.
  Both `locked`.
- 仙侣助手 window: the 10 overflows of the render test were fitted with
  shorter wording (`locked`): `Heal: Off/On`, `Exchange Banished Dew`,
  item columns `Elem.` / `Dur.`, `Auto Quest` (also its stop and
  out-of-sync labels), the four filter checkboxes (`Loot only items
  named:`, `Attack/Gather/Mine only these names:`) and `Auto-Save
  Statistics`. `english_assistant_labels_overflow_report` is now a gate
  (no overflow).

### 12.5 Display-only Chinese

- Web module-level arrays stay Chinese keys and are translated where they
  are shown: tab bar, 助手 pages and sections, 任务挂机 options, phases,
  stop reasons and commission states, chat channels, 签到 weekdays, 社交
  sections, 加点 attributes, item quality. Templates that were built with
  string concatenation are `tf()` templates now (commission titles, 签到
  day labels, route line, last settlement).
- Labels the facade localizes are compared through the same table
  (`潜能点`, `存款`, `金钱`, friend presence), which was broken in English.
- Bevy: HUD fly-out menus (actions, PK modes, help, map names) and social
  window titles are translated at display only; they stay keys.
- Entity names inside client messages are shown through the name table:
  `需要{n}级{skill}`, `需要物品 {}`, `未知的技能：{name}`, 洗练 / 当前装备 item
  names, the 欧冶子 target, assistant statistics and sale lines, the web
  trade result, shop owner and `没有通往{}的路线`.
- Electron: the window keeps its localized title (`page-title-updated` is
  prevented; `仙侣奇缘` comes from the glossary through
  `export_shell_tables.py`'s `SHELL_NAMES`).
- Windows uninstall message boxes: `export_shell_tables.py` also writes
  `launcher/crates/xlqy-launcher-core/src/i18n_table.rs`; `i18n::t`/`tf`
  translate the confirm, done and failure boxes in the player's launcher
  language or the Windows UI language (`GetUserDefaultUILanguage`).

### 12.6 Web 任务 tab

`projection/tasks.rs` (`TaskLogView`, one flat class to keep the
wasm-bindgen glue small) projects `world.quests` and `world.task_query`:
title, status, chapter, step NPCs, current step, description, reward and
objective lines (`击败 野狼 3/10`), unfinished tasks first, and the 任务查询
rows (NPC, task, level, taken). Titles, NPCs and objective targets go
through the session's name table; the step, description and reward texts
arrive localized from the server. `ui/tasks/TasksPanel.tsx` shows the log as
cards and 任务查询 as a table (`任务日志` / `任务查询` switch); the tab bar has
nine entries.

### 12.7 Translations

New strings went through `translate_domain.py` (ui.web 15, ui.client 7,
ui.launcher 2; 22 proxy calls). Rerunning a whole domain without the
`--budgets` file of the Phase 1 width pass brings back the first, wider
answers from the cache, so only the entries of new units were merged into
the catalogs; existing entries are unchanged. `任务` (tab label) is a
glossary identity literal with no unit and was added by hand (`locked`).

### 12.8 Tests

| What | Where |
|---|---|
| Quest result NPC name, Chinese byte-identical, TaskPanel identity, `SessionLocale` sharing, `C2sSetLocale` round trip, choice rows within 51 cells | `server/crates/shared/src/i18n/phase3_tests.rs` |
| Switch over the WebSocket server: Chinese → English (name table, task snapshot, English system text), English → Chinese (catalogue without names), unknown value keeps the language | `server/crates/server/src/ws/i18n_ws_tests.rs` |
| Language resolution with the system language | `client/src/runtime/locale_pref.rs` |
| Table row wrapping and the following row moving down | `client/src/screen_ui/dialogue/table_tests.rs` |
| In-game switch sends `C2sSetLocale` once, not before login; task page names | `client/crates/web-facade/src/game/tests/i18n_tests.rs`, `projection/tasks.rs` |
| 任务 tab, browser default language | `web-companion/test/ui_tasks.test.tsx`, `ui_pregame.test.tsx` |
| Uninstall dialog texts, system language mapping | `launcher/crates/xlqy-launcher-core/src/i18n.rs` |
| Electron system language, window title | `desktop/electron/mode.test.js`, `i18n.test.js` |

### 12.9 Still open

- Human review of every `machine` entry (D7).
- Chat and system-log lines keep the language they arrived in (history is
  not re-translated after a switch).
- Bare literals still listed in `literal_allowlist/client.tsv` outside the
  modules of §12.10 (text-mode dump `text.rs`, HUD fly-outs, assistant
  config keys, ...) are identity keys or translated at display; the list
  only shrinks.

### 12.10 Switch round trip and attribute text (2026-11-19)

Report: "切换中文之后，有些还是英文，有些东西也没 english，比如设置，还有装备属性的".

Problems found:

| Group | Problem | Fix |
|---|---|---|
| Left in the old language | A catalogue re-sent by `C2sSetLocale` only replaced the cached catalogue; the current world kept the old item and skill descriptions until the next full World frame (Bevy native and web platform, and the web facade `WorldStore`) | `runtime::inbox::install_catalogue` and `WorldStore::receive` re-hydrate the current world at once |
| Never English: 系统设置 | The 25 option labels were a `const` array of bare literals | `SystemOption::label` is a `tr!` match; four labels hand-shortened to the 106 px slot (`Minimap Coords`, `Friend Alerts`, `Hide Players`, `Auto-Potion`) |
| Never English: item hint | 品质类别 quality/class names, 需要性别/需要职业 values, 需要等级, 符纸/任务 kind labels, food 每秒恢复… labels and pool names were bare `const` arrays; descriptions were cut every ten characters (mid-word in English); English lines overflowed the 132 px panel | `tr!` everywhere; `item_hint::wrap` word-wraps non-CJK lines and descriptions at 22 cells (Chinese lines are untouched) |
| Never English: equipment attributes | 洗练 stat/tier names, 欧冶子 upgrade stats, mode titles, 神器碎片, upgrade gem/material names | `tr!` labels, `{} +{}%（{}）` / `{} +{}（{}）` templates, gem and material names through the name table |
| Never English: 人物属性 / 查看资料 | Profession (identity key), 地仙, 花名 suffix 仙子/使者 and the flower name, 取消 | `tr_ui` at display, `character::model::rota_title` (shared with the social profile) |
| Never English: skills hint | 需要职业 value, effect keys, `增加`+label concatenation, the BASIC pool check compared translated labels | translated values, a `pool` flag, word-joined labels, wrapping to the 120 px panel |
| Never English: other | 取消/交易/锁定/解锁/摆摊 buttons (dialogue, trade, chat clear, guild modal, 背包, 洗练), 生活技能 operations (skill names through the name table: `i18n::display_label`), HUD 死亡 state, server label and its hint, overhead 五行 suffix, web sheet 生命/体力 (the status bar gauge looked for `t('生命')` and found nothing in English), web equip slot labels and bag errors | wrapped / translated at display |

| Never English: HUD map | The top bar `杭州城[63,121]` used the identity map name (found by the browser E2E) | the session name table; an English name is cut to the 19-cell slot before the coordinates |
| Inconsistent: 通天塔 | The tower was "Tower of Babel", "Heaven-Reaching Tower", "Tongtian Tower", "Tower of Ascension" or "Sky Tower" depending on the message (page title vs 活动大使 menu) | every English entry whose source names 通天塔 says `Sky Tower` (`locked`, misc/server.messages/dialogue.choices) |
| Never English: composed server text | A server message formatted into another (the 通天塔 page's `上周未登塔，本周不能扫荡` line) was matched by the outer template only; the inner clause stayed Chinese | `render_entry` translates a CJK argument that is not a glossary name as a message of its own (`system_text_match`, shorter text, so it terminates) and drops the inner full stop |

New locked entries (`ui.client`): glossary identity literals used as UI
labels (`符纸`, `任务`, `地仙`, `神器碎片`, `死亡`, `仙侣奇缘`) and the two
洗练 templates.

Tests:

| What | Where |
|---|---|
| Every item kind with every attribute (强化, 洗练, timed effects, 五行, requirements, pet, food) has no CJK in English and fits 22 cells; Chinese unchanged; English descriptions wrap at words | `client/crates/core/src/item_hint/i18n_tests.rs`, `wrap.rs` |
| 系统设置 labels translated and within 17 cells | `client/crates/core/tests/system.rs` |
| zh → en → zh → en through the real egui views (系统设置, 人物属性, weapon hint) with the name table switched as the server does: identical renders per language, no CJK in English, no English in Chinese | `client/src/screen_ui/i18n_switch_tests.rs` |
| Guarded modules (item hint, equipment progression/upgrade, system, character, skills hint, ...) have no bare literal and every key has an English entry | `client/tests/i18n_module_coverage.rs` |
| Re-sent catalogue re-hydrates the world; Chinese catalogue clears the web name table | `client/crates/wire/src/session_link/tests.rs`, `client/crates/web-facade/src/game/tests/i18n_tests.rs` |
| One tower name in every English entry; the tower page with the 扫荡 line fully English | `server/crates/shared/src/i18n/tower_tests.rs` |
| Browser: 人物属性, 任务, 背包 open, weapon hint hovered, 系统设置 buttons clicked zh → en → zh → en | `client/test/locale-switch-pwright.py`, `production_locale_switch_browser_flatbuffers_e2e` |
- Text baked into UI images (Phase 3).
- ~~The web page's load-failure text (`main.tsx`) is shown before the facade
  exists and stays Chinese.~~ Done in §13.1.

## 13. Remaining gaps closed (2026-11-20)

The last places where an English session still showed Chinese.

### 13.1 Web companion

- Module-level arrays (76 literals: tab bar, 助手 pages, 任务挂机 phases and
  stops, commission states, chat channels, 签到 weekdays, 社交 sections, 加点
  attributes, item quality, activity shortcuts) were checked one by one: each
  is a key translated where it is shown (§12.5). `ui_english.test.tsx` now
  asserts that every one of them has an English entry in the real WASM table.
- Two texts were still Chinese: the 福利 account line was a bare template with
  a Chinese ternary inside (`（含本角色）`), and the 助手 skill-slot
  `aria-label` had two adjacent placeholders (`${caption}${index + 1}`). The
  account line is now a `tf()` template plus `t('（含本角色）')`, the label one
  template per slot kind.
- The load-failure text of `main.tsx` (shown when the facade itself failed)
  picks English or Chinese from the remembered or browser language directly;
  the English text is the `data-failed-en` attribute of `index.html` because
  the JS bundle had only 38 bytes of gzip headroom (now 1 byte:
  174,999 of 175,000).
- `ui.web`: 435 of 435 units translated.

### 13.2 Launcher and Electron

| Text | Before | Now |
|---|---|---|
| Native window title (`仙侣奇缘2 启动器` / `安装程序`) | always Chinese (`document.title` does not reach a Tauri window) | `app::window_title` in the launcher language at start; `set_locale` retitles the window |
| Uninstall message box caption (`仙侣奇缘2`) | Chinese | `i18n::t(locale, DISPLAY_NAME)`; `shell::message_box` takes the title |
| WebView2-missing dialogs (title, question, failure) and the non-interactive message | Chinese | `i18n::installed_locale()` (launcher setting, else system language); the failure text had a Markdown link in English, now plain text |
| Electron content errors (`content.js`) | the problem list and the repair hint were Chinese values inside an English template; every key with a `\n` escape never matched (the shells see real line breaks) | the shell runtime's `message()` translates Chinese values line by line as messages of their own (like the server, §12.10); `export_shell_tables.py` converts `\n` escapes of JS sources; the `类型不对` line is one template per case |

`ui.launcher`: 112 of 114 units. Left: the launcher self-test's glyph sample
`界面：${labels.join(" · ")}` (a render check, not player text; its placeholder
holds a non-ASCII separator) and one internal line marked skip.
`inventory.py` no longer scans the generated `i18n_table.rs` (an output whose
keys were counted as launcher sources).

### 13.3 Server panels

Frames whose display text was built by the server but never passed the send
boundary in English (`i18n::panels`, `PANEL_FRAMES`):

| Frame | Fields localized | Identities kept |
|---|---|---|
| `S2cPlayerLogPage`, `S2cPlayerLogAppend` (日志) | `entries[].text` | `subject`, `subject_id`, `counterpart`, `place`, every number |
| `S2cWelfareStatus` (福利) | `message`, source labels, every reward list (`金创药×3、铜钱×100` → `Wound Salve x3, Copper Coins x100`), season name, achievement name/category/description/contents | achievement `id` |
| `S2cAfkStatus` (任务挂机) | `message`, `quest_log`, commission rewards; task, target, map and item names through the glossary (display only, never sent back) | – |
| `S2cEquipmentUpgradePreview` / `Result`, `S2cEquipmentRefineState` | `message` | item and gem names |
| `S2cStateUpdate` (in `DISPLAY_FRAMES`) | buff hover hints (`status_effects[].hint`: skill name, `等级 L/Max`, `增加命中 5`) | `effect_id`, `sale_ad` (player content) |

Chinese sessions return before decoding (byte-identical). Frames without CJK
are skipped by a raw-byte pre-check.

Source changes so that every line can be matched back:
- `player_log/text.rs`: the 8 log templates with adjacent placeholders
  (`拾取了{subject}{n}`, `购买了{subject}{n}，花费{}{}`, ...) became one
  template per case (quantity one or more, 金钱 or 元宝, with or without
  cost). Chinese output is unchanged.
- `rewards/ambassador.rs`: the 灵兽谷/御风台 page line
  (`…你的{what}{progress}`) and its difficulty rows (built with bare
  `format!`) are one `tr!` template per trial and case.
- Template order: ties in literal hanzi now go to the longer literal text, so
  `铜钱×{}` wins over `铜钱{}` (the activity task reward text is now
  `Numen x30, Copper Coins x10000` instead of keeping the `×`).

### 13.4 Translation run

`translate_domain.py --only-missing` translates only units without a current
entry and merges into the catalog and the work file (every other entry,
including machine entries, is kept; no cached first answers come back).
Run on `server.messages`, `ui.web`, `ui.launcher`, `tasks.text`: 14 proxy
calls (`gemini-3-flash-preview`, review `gemini-3-pro-preview`). The new
entries were then aligned with the existing terms (元宝 Yuanbao, 金钱 Gold,
灵兽谷 Beast Valley, 御风台 Wind Terrace, `xN`) and the two 仙币 reward texts
with the broken `<BR经验` source tag were translated by hand; these entries
are `machine` with the check `agent-edited` (no human review).

| Domain | Before | After |
|---|---:|---:|
| server.messages | 1,255 / 1,420 | 1,277 / 1,433 |
| tasks.text | 2,956 / 2,958 | 2,958 / 2,958 |
| ui.web | 431 / 433 | 435 / 435 |
| ui.launcher | 111 / 114 | 112 / 114 |
| Total | 29,412 / 29,634 | 29,441 / 29,649 |

Every remaining missing unit is not player text: asset and script paths,
animation action keys, internal errors and log lines, test fixture names,
design notes in data, two asset paths in a `Select` option list, the
self-test glyph sample, and three code literals with adjacent placeholders
that are not shown to players (`text.rs` text-mode dump, a `tracing` line).

### 13.5 English scan

Compiled English outputs grepped for CJK: the server table (27,568 English
texts), the client table (1,777), `launcher/ui/i18n.js`,
`desktop/electron/i18n.js` and `i18n_table.rs` (114 each), the UI image
declaration (191 labels): none contains CJK.

Chinese that English players can still see, by design or left open:
- Identity names on the wire (items, NPCs, maps, tasks); clients show them
  through the login name table. Player content (names, chat, guild notices,
  stall titles) is never translated.
- `S2cGuildInfo` member rank and title, and `S2cFriendProfile` profession /
  relation / location text, are passed through as sent.
- Chat and system log lines already received keep their language after a
  switch.
- Image text left in §11.8 (the 帮 icon glyph, the 18 HUD button captions of
  `help-interface`).
- Human review of every `machine` entry (D7) is still open.

### 13.6 Tests

| What | Where |
|---|---|
| 日志 page and append in English (item names, `xN`), typed fields kept, Chinese byte-identical, every log template variant has an entry; 福利 labels and reward lists; 任务挂机 names and rewards; buff hints with `effect_id` and `sale_ad` kept | `server/crates/shared/src/i18n/panels_tests.rs` |
| State update round trip | `phase2_tests.rs` `display_frames_round_trip_byte_for_byte` |
| Module-level labels and the split templates have English | `web-companion/test/ui_english.test.tsx` |
| Window title per language; WebView2 dialogs English (no Markdown) and Chinese unchanged | `launcher/crates/xlqy-launcher/src/app.rs`, `xlqy-launcher-core/src/webview2.rs` |
| Composed content error English line by line | `desktop/electron/i18n.test.js` |

## 14. 切磋 / 仇杀 messages (2026-11-20)

The PK-mode work (docs/design/pvp-duel-vendetta.md) added these entries, all
`reviewed`:

| Domain | Source | English |
|---|---|---|
| server.messages | 你的好友『{}』被『{}』杀死了 | Your friend "{}" was killed by "{}". |
| server.messages | 你的队友『{}』被『{}』杀死了 | Your teammate "{}" was killed by "{}". |
| server.messages | 本门『{}』被『{}』杀死了 | Guild member "{}" was killed by "{}". |
| server.messages | 通缉犯『{}』被『{}』捉拿归案并流放{}小时 | Wanted criminal "{}" was captured by "{}" and exiled for {} hours. |
| ui.client | 切换一次PK模式最少间隔3分钟 | You can switch PK mode only once every 3 minutes. |
| ui.client | 30级以下无法开启仇杀PK模式 | Vendetta mode requires level 30. |
| ui.client | {}秒后退出游戏…… | Leaving the game in {} seconds... |
| ui.client | 你取消了退出游戏 | You cancelled leaving the game. |
| ui.client | 白名 / 浅红名 / 红名 / 深红名 | White / Light Red / Red / Dark Red Name |
| ui.web | PK模式, 和平, 切磋, 仇杀, 取消退出 | PK Mode, Peace, Spar, Vendetta, Cancel Leaving |
| ui.web | 当前：${…} · PK值 ${…}（${…}） | Current: ${…} - PK Points ${…} (${…}) |
| ui.web | ${…}秒后退出游戏…… | Leaving the game in ${…} seconds... |

Glossary terms (`tools/i18n/llm/core_terms.json`, game systems): 切磋 =
Spar, 仇杀 = Vendetta, 和平 = Peace. The earlier machine entries 仇杀 =
"Hostile" and `{name}[切磋]` = "{name}[Duel]" were aligned to these and
marked `reviewed`. The remake-only 你击败了『{}』 was removed from the code
(design §7 Q7), so its orphan entry was dropped.
