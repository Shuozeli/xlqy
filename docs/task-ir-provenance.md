# Task IR provenance

`data/tasks/task_ir.json` (about 41 MB) is **generated data**. Do not edit it by
hand. The server reads it once at startup through `TaskIrCatalogue::load`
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

Two places in `task_ir.rs` reinterpret the generated data. If the compiler is
ever fixed or rerun, check these first:

- `repair_selected_source_parser_losses` used to add an in-memory
  `GiveGold(860)` after the `EndIf\t GiveGold(860)` line in `行者之路奖励`.
  `KsScript::Parse` parses only the first statement on each physical line
  (KsScript.cpp:290-311 `break`s after the first match), so the original server
  never ran that trailing call. The repair was removed on 2026-11-14; the
  function is now a no-op.
- `source_loaded_program` drops every instruction at or after
  `source_vm_first_invalid_line` in a `source-vm-truncated` script. This matches
  `KsScript::Parse` (KsScript.cpp:300-302), which stops building the program at
  the first invalid line. The compiler keeps those rows only for diagnostics and
  marks them `source_vm_reachable: false`.
