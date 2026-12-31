# XLQY 3.0 任务脚本 IR v2 & 自研 DSL 重设计方案

> 基于仓库现行任务脚本包实测盘点（**3,588 份脚本**、**176,534 条可达指令**、**45,722 行 Task IR 子系统代码**）。

---

## 一、现状痛点（为什么必须重设计）

| 维度 | 现状实测数据 | 核心问题 |
|---|---|---|
| **数据体积与格式** | `data/tasks/task_ir.json` **39.48 MiB**（另含 `task_presentation.json` 1.94 MiB、`task_objectives.json` 0.96 MiB） | 每条指令冗余存 `raw` 源码（4.59 MiB 净载荷）、`comment`、不可达指令；每次启动走 `serde_json` 反序列化，与项目「静态表全 FlatBuffers、零运行时 JSON」架构背道而驰 |
| **加载期补丁膨胀** | 启动顺序执行 **21 个 AST 补丁 pass**（`task_ir/` 24 个生产模块 **5,805 行** + `task_ir.rs` **11,950 行** = **17,755 生产行**） | 每次改玩法（魔魄、经验丹、八仙、藏珍阁、被禁锢的元神）都要按 `sha256` + `source_line` 拼接 IR，甚至在启动期用 `serde_json::json!` 拼指令 |
| **语言级安全陷阱** | 道具脚本默认 `consume = true`（`UseItem(0)` 反向声明不消耗） | 漏写 `UseItem(0)` 即导致条件不符早退直接吞道具（已实锤「被禁锢的元神」及另外 7+ 个任务/礼包道具） |
| **无编译期校验** | 现存 **1,188 处断链** `script_handoff`、**25 份截断脚本**（`source-vm-truncated`）、264 个字符串匹配 opcode | 道具名、地图名、脚本路径全靠原始中文字符串运行期查表；菜单用 1-based 序号 `If($S == 3)`，删 1 项要重编全部后续分支 |
| **运行期开销** | 每次玩家对话都整份 `IrScript::clone()` 进 `TaskVm`；`If`/`EndIf` 线性扫描匹配 | 内存拷贝浪费；同时存在历史遗留的 client/server 双脚本分裂（`RunTask`/`RunScript` + `SendTaskVar`/`GetTaskVar`），尽管客户端早已不跑脚本 |

---

## 二、新架构总览：两层清晰解耦

```mermaid
flowchart LR
    DSL["人类可写源码<br/>data/scripts/**/*.xlqy"] --> Comp["离线编译器 + 静态校验器<br/>xlqy3-scriptc (Rust)"]
    Legacy["过渡期老脚本<br/>task_ir.json (逐批迁出)"] -.->|"Phase 1-2 混合编译"| Comp
    Cat["静态目录<br/>catalogue.fbs / 地图 / NPC"] -->|"编译期 ID 绑定与校验"| Comp
    Comp -->|"CI 静态门禁<br/>(断链/消耗/类型报错即阻断)"| FBS["零拷贝二进制 IR<br/>data/tasks/scripts.fbs"]
    FBS -->|"启动一次加载 (零锁/零JSON)"| VM["类型化枚举 VM<br/>ScriptVm (预计算跳转)"]
    VM -->|"沿用现有原子事务边界"| World["TaskWorldAction<br/>先落盘后广播"]
```

### Layer A：人类可写的自研源码 DSL（`data/scripts/**/*.xlqy`）

极简、强约束、对 Git Diff 友好的领域脚本语言（不引入通用图灵脚本复杂度）：

1. **彻底消除「客户端/服务端」脚本分裂**：一份脚本统一写对话（`say` / `choose` / `prompt_text` / `sleep`）与权威结算（`give_item` / `take_item` / `add_exp` / `teleport`），编译器原生识别所有挂起点。
2. **默认不消耗道具（从根源消灭吞道具 Bug）**：
   ```xlqy
   on_use item("被禁锢的元神") {
       require quest.stage("【八仙】杀死猪精") == 0 else {
           say_sys(tr("baxian.already_freed", "已经解封过韩湘子元神，无需重复使用"))
           return
       }
       require bag.has(item("黑曜石"), 1) else {
           say_sys(tr("baxian.need_obsidian", "背包中需要有黑曜石才能解除元神禁锢"))
           return
       }
       consume_self()              // 显式消耗，未执行到此行绝不扣道具
       bag.take(item("黑曜石"), 1)
       bag.give(item("韩湘子元神"), 1)
       quest.set("【八仙】杀死猪精", 1)
       say_sys(tr("baxian.freed_ok", "已解除禁锢，获得韩湘子元神"))
   }
   ```
3. **结构化选项块（告别 `If ($S == 3)` 序号耦合）**：
   ```xlqy
   on_talk npc("杭州城/藏仙") {
       say("藏仙", tr("cangxian.greet", "可以用魔魄向我兑换奖励。"))
       choose("藏仙") {
           option tr("cangxian.one", "兑换1个") => exchange_soul(1)
           option tr("cangxian.ten", "兑换10个") => exchange_soul(10)
           option tr("common.leave", "离开") => return
       }
   }
   ```
   删除/插入选项无需重编号任何分支，`cash_menu_pages.rs` 与 `exchange_batch.rs` 直接消失。
4. **一等内置原语**：直接原生支持 `quest.stage`、`var.get/set`、`daily_limit`、`weekly_limit`、`consent.require_both`、`open_panel(...)`、`tr(key, zh_default)`，将现有 **21 个 Rust 加载期补丁** 和 **870 条错别字修正** 直接沉淀为干净的源码改动。

### Layer B：紧凑二进制 IR（`data/tasks/scripts.fbs`）+ 离线编译器（`tools/scriptc`）

完全对齐项目现有 `schema/protocol/catalogue_storage.fbs` 与双棘轮（`runtime_json_ratchet` + `game_thread_ratchet`）：

1. **FlatBuffers 零拷贝二进制表（`schema/protocol/script_catalogue.fbs`）**：
   - 独立服务端 schema（`namespace xlqy3.script_ir`），不并入客户端线协议 `wrapper.fbs`，严格保持「客户端永不接触任务脚本」边界；
   - 全局去重 **字符串池**（`strings[0] == ""`，空字段默认 0 字节）；
   - 强类型枚举编码 `IrOpStorage` / `OperandKindStorage` / `CompareOpStorage` / `ArgKindStorage` / `ScriptRuntimeStorage` / `ParseStatusStorage`；
   - 离线剥离冗余 `comment`、不可达指令（`!source_vm_reachable`）及 96.7% 非 raw-scanner 依赖的 `raw` 源码行，同步重映射 `procedure_indices` 与 `label_indices`；
   - 离线预计算全部 **29,891 条 `If` → `EndIf` 跳转偏移**（`jump_target_plus_one`），运行期 O(1) 跳转，彻底取代线性扫描；
   - 内嵌已校验的 `reset_capabilities`、`query_rows`、`task_hierarchies` 以及 `ScriptAuditSummaryStorage` 审计元数据，与 `source_ir_sha256` / `presentation_sha256` 双向防漂移锁定；
   - Phase 2–3 进一步将 `item(...)` / `map(...)` / `npc(...)` / `skill(...)` / `quest(...)` / `script(...)` 绑定为稠密 `u32` ID 并收敛为定长 struct 指令流（目标体积 **~3–5 MiB**，Phase 1 已由 **41.42 MiB → 11.21 MiB**，净减 72.9%）。
2. **CI 强制静态校验器（Fail-Closed）**：
   - Phase 1：`xlqy3-scriptc --check` 校验 `data/tasks/scripts.fbs` 与源数据严格一致，并输出断链 `script_handoff`、截断脚本、剥离/去重统计；
   - Phase 2：加入引用完整性校验（道具/地图/NPC/技能/任务/子脚本 ID 报错即阻断，清零 1,188 处断链）、`on_use` 消耗安全性检查、`allows_batch` 自动推导与 i18n 文案键自动抽取。
3. **保留最优秀的现有边界**：完全保留 `TaskWorldAction` 与「先原子落盘、再发布世界事件」的多人事务提交层，不动核心存档一致性保障。

---

## 三、三阶段零破坏迁移路线

> [!IMPORTANT]
> 绝不做「一次性大重写」：每个阶段都以全量服务端单测（含 `task_ir` 行为测试与 `scripts.fbs` ↔ `task_ir.json` 3,588 份全量差分回归门禁）做验收，随时可灰度上线。

### Phase 1（已落地）：离线编译器 + `scripts.fbs` 二进制 IR + 零 JSON 生产加载 + 全量差分门禁

- **Schema 与代码生成**：新增服务端专用 [script_catalogue.fbs](file:///schema/protocol/script_catalogue.fbs)，由 `server/crates/server/build.rs` 经 `build_support/flatc.rs` 自动生成零拷贝 Rust 绑定（与 `catalogue_storage.fbs` 规范一致，零外部 `flatc` 依赖）。
- **离线编译器**：新增独立 Rust 工具 `tools/scriptc`（`xlqy3-scriptc`）：
  - 读取并按既有安全契约校验 `data/tasks/task_ir.json` 与 `data/tasks/task_presentation.json`；
  - 全局字符串池去重（61,536 条唯一字符串）、剥离 1,183 条 `comment` 与 1,082 条不可达指令、剥离 169,617 条冗余 `raw` 源码行（仅保留 18 份 `source_if` 兼容脚本、4 类 raw-scanner 指令及 Phase 1 补丁锚点所需的 5,734 行）；
  - 预计算 29,891 条 `If` → `EndIf` 跳转目标并生成 `data/tasks/scripts.fbs`（**41.42 MiB → 11.21 MiB**，压缩至 27.1%）；
  - 支持 `--check`（CI 新鲜度门禁）与 `--audit`（静态审计输出）。
- **生产零 JSON 加载与 O(1) 跳转**：
  - `server/crates/server/src/task_ir/fbs.rs`（零 `serde_json`、零文件 I/O，100% 满足 `runtime_json_ratchet` 与 `game_thread_ratchet`）验证并解码 `data/tasks/scripts.fbs`；
  - `TaskIrCatalogue::load` 生产路径直接加载 `data/tasks/scripts.fbs`，不再在运行期解析 `task_ir.json` 或 `task_presentation.json`；
  - `TaskVm` 在 `op == "if"` 分支优先使用预计算 `jump_target` O(1) 跳转。
- **全量差分回归门禁**：`server/crates/server/src/task_ir/fbs_tests.rs` 逐条比对 `scripts.fbs` 与 `task_ir.json` 全部 **3,588 份脚本** 的语义指令流、跳转目标、`solo_team_gate_blocked`、重置能力表、查询行与真实 `TaskDialogueSession` 执行结果，确保 100% 行为等价。

### Phase 2（已落地）：`.xlqy` 源码 DSL + 静态校验器 + 任务元数据合入 `scripts.fbs` + 全任务子系统零 JSON

- **任务元数据合入 `scripts.fbs`（Schema v2）**：
  - 扩展 [script_catalogue.fbs](file:///schema/protocol/script_catalogue.fbs)（`schema_version = 2`），将 `task_objectives`（386 个任务、1,603 个步骤、1,605 条目标需求）、`quest_people_placements`（743 个地图交互人物索引）、`npc_task_marks`（147 个接取 NPC、22 个 VIP、任务步骤 NPC 及 80 张地图 NPC 表）及 `dialogue_head_paths`（379 条头像资源路径）统一离线编入 `data/tasks/scripts.fbs`；
  - `TaskObjectiveCatalogue::load_with_ir`、`MarkCatalogue::load`、`TaskIrCatalogue::load` 及 `source_dialogue_head_paths` 生产路径全面切换至零 JSON FlatBuffers 解码（JSON 读取器严格收口至 `#[cfg(test)]` 差分门禁）；
  - `task_ir/eight_immortals.rs` 彻底去除 `serde_json::json!`，改为强类型 `IrInstruction` 直接构造；`IrArgument.value` 收敛为无 JSON 依赖的 `IrArgValue` 枚举；
  - `runtime_json_ratchet.rs` 移除了 `task_ir.rs`、`task_ir/eight_immortals.rs`、`task_objectives.rs`、`npc_task_marks/catalogue.rs` 全部 4 个生产 JSON 豁免（全仓生产 JSON 计数 **273 → 253**，文件数 **76 → 72**），并新增 `production_task_scripts_are_flatbuffers_only` 强制门禁；
  - 新增 `scripts_fbs_task_objectives_match_legacy_json_exactly` 与 `scripts_fbs_npc_task_marks_match_legacy_json_exactly` 全量差分测试，证明 FlatBuffers 与源 JSON 100% 字节语义等价。
- **`.xlqy` 自研源码 DSL 前端与静态校验器（`tools/scriptc/src/dsl/`）**：
  - **语法与声明头**：支持 `on_use item("...")`、`on_talk npc("...")`、`script server "..."`、`script client "..."`、结构化 `if (...) { ... } else { ... }`、`choose(...) { option ... => ... }`、`proc NAME { ... }`、`label NAME:`、`let $var = N`、`say(...)`、`run_task(...)` / `run_script(...)`、`tr("key", "zh_default")`、`item(...)` / `npc(...)` / `map(...)` / `skill(...)` / `quest(...)` 类型化字面量；
  - **道具默认不消耗（Fail-Closed）**：新建 `on_use item("...")` 默认不消耗，编译器自动在未执行 `consume_self()` 的所有早退 `return` 与末尾落出路径注入 `UseItem(0)`；静态校验器直接拒绝在安全模式中调用原始 `UseItem(...)`，并在 `consume_self()` 后无奖励直接早退时报错阻断；历史迁入脚本需显式标注 `#[allow(legacy_consume)]` 并纳入 `--audit` 追踪；
  - **Fail-Closed 静态校验规则**：强制校验块平衡（`proc`/`end_proc`、`if`/`end_if`，历史异常需显式 `#[allow(legacy_unbalanced)]`）、禁止重复 `proc`/`label`、校验 `call`/`goto` 目标存在性、校验 `tr(key, zh_default)` 键值唯一无冲突、静态推导 `allows_batch`（识别 121 份可批量使用道具脚本）；
  - **机械反编译器与混合编译**：`xlqy3-scriptc decompile` 内置 100% 无损往返校验（反编译 → 解析 → 校验 → 降级 → 逐指令语义比对）；`xlqy3-scriptc` 自动加载 `data/scripts/**/*.xlqy` 覆盖同名老脚本，并与剩余老脚本混合编译进同一份 `data/tasks/scripts.fbs`（附 `dsl_sources_sha256` 双向锁鲜）。
- **首批高频脚本迁移实测（`data/scripts/**/*.xlqy`）**：
  - 已无损迁移并验证 **1,043 份 `.xlqy` 脚本**（涵盖全部 **365 份道具脚本** `task/物品/` + `task/特殊道具/`、全部 **34 份宝洞脚本**（含 `魔魄奖励`）、`杭州城/藏仙` 与 `江陵府/藏仙`、全部 **107 份主线任务**、全部 **45 份八仙脚本**、全部 **66 份情侣/结婚/离婚脚本**、全部 **5 份师徒脚本** 及 **435 份活动脚本**）；
  - 编译产物 `data/tasks/scripts.fbs` 合并 **44.02 MiB** 全部 JSON 源数据与 1,043 份 `.xlqy` 源码后，体积仅为 **11.69 MiB**（`12,258,376` 字节，压缩至原始 JSON 的 **26.6%**），通过 3,588 份全量脚本差分门禁与全量服务端单测。

### Phase 3（后续演进）：全量迁完 & 退役老 IR 与加载期补丁

- 完成剩余 `talk/`、`trap/`、`task/` 反编译审阅入库 `data/scripts/**/*.xlqy`；
- 将 `ScriptVm` 切换为紧凑定长字节码切片执行（零 `IrScript::clone()`），二进制 `data/tasks/scripts.fbs` 进一步压缩至 **~3–5 MiB**；
- 逐步将加载期补丁沉淀回 `.xlqy` 源码，退役 `task_ir.json`、`task_presentation.json`、`task_objectives.json`、`source_script_inventory.json`、`tools/quest_text/apply_corrections.py`、`source_if.rs` 与字符串 opcode 分发。

---

## 四、工具命令参考

```bash
# 重新编译 data/tasks/scripts.fbs（混合编译 data/scripts/**/*.xlqy + 老脚本 + 任务元数据）
cargo run --release --manifest-path tools/scriptc/Cargo.toml -- --data-dir data --out data/tasks/scripts.fbs

# CI 新鲜度校验（scripts.fbs 必须与 .xlqy 源码及任务元数据严格一致）
cargo run --release --manifest-path tools/scriptc/Cargo.toml -- --data-dir data --out data/tasks/scripts.fbs --check

# 仅输出静态审计报告（含断链、未守卫道具早退、批量使用推导与 tr() 键统计）
cargo run --release --manifest-path tools/scriptc/Cargo.toml -- --data-dir data --audit

# 机械反编译并自动做 100% 无损往返校验
cargo run --release --manifest-path tools/scriptc/Cargo.toml -- decompile --data-dir data --out-dir data/scripts --filter phase2
```
