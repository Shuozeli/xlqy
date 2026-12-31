# Task IR provenance

`data/tasks/task_ir.json` (about 41 MB) is **generated data**. Do not edit it by
hand (text corrections: see [Corrected quest text](#corrected-quest-text)). The server reads it once at startup through `TaskIrCatalogue::load`
(`server/crates/server/src/task_ir.rs`), which checks the schema version, the
authority contract and the summary counts before any session can use it. It is
never served to a client.

## The compiler is not in this repository

The generator is not under `xlqy-game/`. On the development Mac it is in the
parent monorepo checkout (the private git root
that also holds `xlqy-game/`):

| File | Role |
|---|---|
| `xlqy3/tools/compile_task_ir.py` | The compiler. It writes the IR fields the server reads, such as `source_vm_parse_status` and `source_vm_first_invalid_line`. |
| `xlqy3/tools/legacy_script_ir.py` | KmScript line and argument splitting helpers that the compiler imports. |
| `xlqy3/tools/audit_task_scripts.py` | Source roots and the per-line parse audit (`first_invalid_line`). |
| `xlqy3/tools/test_compile_task_ir.py` | The compiler's tests. |

The compiler runs from the `xlqy3` checkout root. By default it reads
`xlqy3/data/tasks/source_script_inventory.json`, the original
`GameClient/Src/Function.cpp` and `GameServerMySQL/Src/GameFunc.cpp` (recorded
under `sources` in the JSON, with their SHA-256 hashes), and writes
`xlqy3/data/tasks/task_ir.json`. The result was then copied into
`xlqy-game/data/tasks/` by hand. On this machine today:

- `xlqy3/data/tasks/` does not exist. Only `items/` and `skills/` are there, so
  the inventory input has to be regenerated (`xlqy3/tools/audit_task_scripts.py`)
  before the compiler can run again.
- The `originalxlqy2/` tree named in `sources` is not checked out next to the
  repo. The same C++ sources are in `~/projects/xlqy/xlqy2`.
- The copy step is not scripted, and nothing in CI checks that the committed
  JSON matches a fresh compile.

## Runtime adjustments made on load

These places reinterpret the generated data. If the compiler is
ever fixed or rerun, check these first:

- `行者之路奖励` pays 860 money behind an `EndIf` on the same line.
  `KsScript::Parse` parses only the first statement on each physical line
  (KsScript.cpp:290-311 `break`s after the first match), so the original server
  never ran that call. Since 2026-12-29 it is paid (owner decision;
  `task_ir/source_line_repairs.rs`), under the ten loop quests of a day.
- `source_loaded_program` drops every instruction at or after
  `source_vm_first_invalid_line` in a `source-vm-truncated` script. This matches
  `KsScript::Parse` (KsScript.cpp:300-302), which stops building the program at
  the first invalid line. The compiler keeps those rows only for diagnostics and
  marks them `source_vm_reachable: false`.

`repair_source_lines` (`task_ir/source_line_repairs.rs`) repairs two wrong
lines: it skips the private-server advertisement that the repacked archive added
to the three 传功长老 scripts, and gives the player's farewell in `渔翁.txt` back
to the player.

## Corrected quest text

The original scripts have many wrong characters (节哀顺便, 界时, 来不急 …). The
reviewed corrections are in `tools/quest_text/corrections.json`, one whole
original string to one whole corrected string. `apply_corrections.py` in the same
directory writes them into the generated files under `data/tasks`,
`data/dialogues` and `data/i18n`, and refreshes the recorded
hashes. This is the one allowed change to `task_ir.json` outside the compiler.

- To fix another line, add it to `corrections.json` and run
  `uv run python tools/quest_text/apply_corrections.py`.
- Run it again after regenerating any of those files.
- Names of NPCs, monsters, items, maps and quests are lookup keys. They are never
  corrected here, only sentences that misspell them.
- `tools/tests/test_quest_text_corrections.py` fails if a correction is missing
  from the data.

## Reward sentences

The original reward sentences of 89 quest steps named another sum than the
scripts pay, left something out or said 「若干」. `tools/quest_text/rewards.json`
holds what is paid; `apply_corrections.py` writes the Chinese and the English
sentence from it, after the corrections above.

- `tools/quest_text/paid.py` walks every way through the scripts that finish a
  quest and adds up what they pay. `python3 tools/quest_text/paid.py 千金换蟹`
  prints it beside the sentence.
- `tools/tests/test_quest_rewards.py` compares every reward sentence with that,
  both ways: a number in a sentence must be paid, and what is paid or given must
  be in the sentence. Festival quests are left out.
