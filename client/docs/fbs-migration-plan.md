# 迁移计划：Bevy 客户端 JSON → FlatBuffers 线

状态：历史迁移账本；生产网络 FlatBuffers cutover 已完成，剩余边界以
[`../../docs/runtime-json-cutover.md`](../../docs/runtime-json-cutover.md) 为准。

下文“现状”和步骤记录迁移发生时的代码，不是当前 runtime 描述。

目标：Bevy 客户端不再吃 JSON 文本，改吃 fbs 二进制；`xlqy-core` 彻底去掉 `serde_json`。

## 现状（已核实）
- **Bevy 客户端**：WS **文本帧** → `serde_json::from_str::<Value>` → `gs.v`（`main.rs` net onmsg）。每 tick 一份**全量快照 JSON**。
- **`:8899`** = xlqy3 引擎 `server`（跑在 `xlqy-canvas/xlqy3/engine`）。canvas 客户端走 fbs 线；这条连接喂 Bevy 的是 JSON。
- **fbs 线是事件流**（wrapper.fbs S2c union ~40 个 `S2c*`：`S2cAttrUpdate/S2cInventory/S2cSkillList/S2cTaskPanel/S2cShopList/S2cChat/S2cGoldUpdate/S2cEnterMap/S2cNpc*`…），**不是**单张全量表 → 客户端要**累积事件**成状态。
- **schema 缺口**：S2c 里没有 team/friend(仇人/屏蔽)/trade/userdata/nearby。静态物品与技能目录由离线编译的 `catalogue_storage.fbs` 单独承载，不进入网络 union。

## 关键设计：owned `WorldSnapshot` 作解耦层
`xlqy-core` 引入一个**自有 typed** `WorldSnapshot`（char/bag/equip/skills/skill_defs/item_defs/quests/nearby/team/friends/enemies/blocked/trade/userdata/chat/gold/…）。
- `build_view` / `item_tooltip` / `reduce` / `FakeBackend` 全部读/写 `WorldSnapshot`（不再是 `serde_json::Value`）。
- **core 无 serde、无 fbs、无 wasm** —— 依旧纯 + 秒级测试。
- 线层（fbs 解码）在 core 之外：把 S2c 事件**apply**进 `WorldSnapshot`；把 `ServerAction` 编码成 C2s。core 对「线是 fbs / JSON / Fake」无感。

```
[fbs S2c bytes] --apply--> WorldSnapshot <--mutate-- FakeBackend(测试)
                               │
                     build_view / item_tooltip (纯)
                               │
                           ViewState (typed)
```

## 分阶段

### Phase 1 — WorldSnapshot（core 去 serde_json），不动线 ★先做
- 定义 `WorldSnapshot`（owned typed），覆盖 build_view/tooltip/FakeBackend 现在从 `gv[...]` 读的一切。
- 重写三者签名：`&WorldSnapshot` / `&mut WorldSnapshot`。
- 测试 fixture：JSON → **Rust builder**（`WorldSnapshot::builder()...`），彻底去 serde_json。
- 产出：**xlqy-core 零 serde_json**。bin 暂时加个 adapter 把它的 JSON `gs.v` → `WorldSnapshot`（serde_json 留在 **bin**，不在 core）。
- 风险低、自包含、不碰线；直接兑现「core 去 serde」。

### Phase 2 — bin 里 fbs 解码（二进制帧）
- bin 依赖 fbs 生成类型（path dep → `xlqy3-shared`，或抽一个 slim fbs крейт）。
- WS 收 **二进制帧**（ArrayBuffer）而非文本；`apply(S2c事件, &mut WorldSnapshot)` 累积状态。
- 客户端连到真正的 fbs `/ws`（canvas 已在用的那条）。
- 删掉 Phase 1 的 JSON adapter + bin ingest 里的 serde_json。
- 决策：确认 flatbuffers-rs 生成码能编到 `wasm32`（应可，纯 Rust + runtime）。

### Phase 3 — schema 补全（server + fbs）
- 给 S2c union 补缺表：`S2cTeam / S2cFriendList(好友/仇人/屏蔽) / S2cTrade / S2cUserData / S2cNearby`。静态目录继续由 server/client 构建产物读取，不通过 S2c 下发。
- server 填充这些；client `apply` 进 `WorldSnapshot` 对应字段（Phase 1 已建好）。
- 逐窗推进，每个：fbs 表 → server encode → client apply。

### Phase 4 — C2s 编码
- `ServerAction` → fbs C2s（`C2sEquip/C2sUseItem/C2sMoveItem/C2sUseSkill/C2sItemCommand/C2sSkillCommand`… 已存在）。替换现在的 JSON action 发送。
- 补我们造的动作缺的 C2s（movebag/alloc/portrait/social/friend/trade… 按需加表）。

### Phase 5 — 收尾
- 全仓移除 serde_json（core 在 P1 完成；bin ingest 在 P2、发送在 P4）。仅保留可选的调试输出。

## 待定决策
1. **测试 fixture**：Rust builder（纯净，稍啰嗦）✅推荐 vs 保留 JSON + test-only serde loader。
2. **fbs 解码放哪**：新 `wire` крейт（bin 更薄、可复用）✅推荐 vs 直接放 bin。
3. **fbs 类型来源**：path dep `xlqy3-shared`（跨 workspace）vs 抽一个 slim 只含 protocol 的 fbs крейт ✅推荐（避免把整个 server 依赖拖进 wasm）。
4. **有状态累积**：客户端从「每 tick 全量」变「累积事件」——与真实 wire 一致，需确认接受。

## 建议顺序
**Phase 1 先做**（最大 core 价值、不碰线、保持纯测试、直接去掉 core 的 serde）。Phase 2–4 是真正的线迁移（更大、跨仓、需要跑 server）；Phase 3 是协调 schema+server 的活。

---

## 收敛决策（讨论后确定 2026-08-14）
1. **测试全 typed、`==`、不碰 JSON**。fixture = Rust builder。顺带把 ViewState 里为 JSON 而留的 stringly-typed 字段**枚举化**（这样才能干净 `==`）：
   - `modal: Option<String>` → `Option<ModalView>`（Confirm{msg}/Input{prompt}/Dialogue）
   - `windows_open: Vec<String>` → `Vec<WindowId>`
   - `chat_channel: String` → `ChatChannel`
   - skill `state: String` → 枚举；tooltip `kind`/`equip_slot: String` → 枚举
2. **`wire` crate** 承载 fbs 解码。
3. **slim protocol bindings crate**：`wire` 只依赖「protocol fbs 生成绑定 + flatbuffers runtime」，**不** path-dep 整个 `xlqy3-shared`（它含 models/formulas/encode + flatc build，会把无关/非-wasm 代码拖进 wasm 包）。flatbuffers-rs 是我们自己的，直接对 `schema/protocol/*.fbs` 生成 slim 绑定即可。
4. **先 Path A（每 tick 全量快照表 `S2cWorldSnapshot`）**：client 整体替换 `WorldSnapshot`，无累积、无重连 resync 问题，和现在 JSON 语义一致。以后有带宽压力再单独优化到 Path B（增量），`WorldSnapshot` 层不变。
5. **断线**：WS=TCP → 连接内不丢包/不乱序；断线重连 = 拿下一张全量（Path A 天然解决）。
6. **wasm 风险 de-risk**：P2 先做 spike——生成 protocol 绑定 + 最小 wasm crate 解码一条 S2c；编不过就**改 flatbuffers-rs 生成器**（是我们自己的）。

## 执行方式（user）
**一个一个改，做完一个汇报，等确认再继续**——不要一次性全做完。
