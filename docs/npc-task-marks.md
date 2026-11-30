# NPC 头顶任务标志（叹号 / 问号）

原版客户端会在可接任务或与当前任务有关的 NPC 头顶画一个动画标志。本文记录原版机制（引用
`archive/xlqy2` 源码行号）以及重制版的实现。

## 原版机制

### 数据来源

| 文件 | 读取位置 | 用途 |
| --- | --- | --- |
| `\Task\TaskNPC.ini` | `GameClient/Src/TaskLog.cpp:131`（`m_CanTask`） | 每个 NPC 一节：`数量`、`任务N`、`等级N` |
| `\Task\VIP.ini` | `TaskLog.cpp:132`（`m_VIP`） | 重要 NPC：`等级`（缺省 1）、`标识`（缺省 0） |
| `\Task\<任务>.txt` | `TaskLog.cpp:388-424`（`AddNpc`） | 当前步骤节的 `NpcNum` / `Npc1..NpcN` |
| 当前地图 `.npc` | `TaskLog.cpp:380-386`（`LoadNpc`） | 只有本地图存在同名摆放的 NPC 才进入 `m_TaskNpc` |
| 任务记录 `m_IniFile` | `TaskLog.cpp:357-369`（`NM_TASK_LOG`） | 已接（含已完成）任务及其 `完成` 步骤值 |

### 判定（`KmTaskLog::CanTask`，`TaskLog.cpp:525-536`，对本地图每个 NPC）

只处理 `m_Action == ACT_TALK` 且未死亡（`m_State != NPC_DIE`）的 NPC（`TaskLog.cpp:547`、`587`）。

1. **叹号**（`NpcCanTask`，`TaskLog.cpp:538-579`）：按 `TaskNPC.ini` 中 `任务1..任务数量` 的顺序，
   找第一个**不在任务记录里**的任务（`!m_IniFile.FindSection(TaskName)`，`TaskLog.cpp:561`）：
   - 角色等级 ≥ `等级N`：`\Face\任务标志.Img`（黄色叹号，`TaskLog.cpp:565-566`）；
   - 还差 1–4 级（`等级N - 角色等级 < 5`）：`\Face\任务标志1.Img`（灰白叹号，`TaskLog.cpp:568-569`）；
   - 差 5 级以上：跳过这一格，继续看下一个任务（`continue`）。
   - 选中一个就结束（`return`）。已在任务记录中的任务（进行中或已完成）不会再出叹号，
     直到脚本 `删除任务` 把记录删掉（`GameMain.cpp:3222-3224`）。
2. **问号**（`VIPFlag`，`TaskLog.cpp:581-606`）：只在没有叹号时判断，NPC 必须在 `m_TaskNpc` 中：
   - `m_TaskNpc` = 任务记录中每个任务**当前步骤**（`完成` 值对应的数字节）的 `Npc1..NpcN`
     （`AddNpc`，`TaskLog.cpp:388-424`；已完成任务的 `完成` 值没有对应节，因此不加任何 NPC），
     加上角色等级 ≤ `VIP.ini 等级` 的重要 NPC（`AddVIP`，`TaskLog.cpp:433-464`，判断在 `444`）。
   - 若该 NPC 在 `VIP.ini` 中：`标识` 非 0 时画 `\Face\蓝问号.Img`（蓝色问号，`TaskLog.cpp:593-598`），
     否则什么也不画；
   - 其他任务 NPC：`\Face\问号.Img`（黄色问号，`TaskLog.cpp:602-603`）。

原版没有单独的"可交任务"标志：进行中的任务，其当前步骤的 NPC（通常就是交任务的人）显示黄色问号。

### 刷新时机

`KmTaskLog::Update`（`TaskLog.cpp:143-220`，最后调用 `CanTask`）在载入地图（`GameMain.cpp:386`）、
收到角色数据（`988`）、任务记录变化（`TaskLog.cpp:364-369`）、删除任务（`GameMain.cpp:3224`）时执行；
升级只重跑 `CanTask`（`GameMain.cpp:1422`）；新 NPC 出现时单独判定（`GameMain.cpp:919-920`）。

### 绘制（`blade2/src/KmObj.cpp:97-106`）

只在 `m_Type < TYPE_MPC`（非玩家）的分支绘制：

```
Y = Y - Image->GetCenterY() + pFrame->OffsetY - 25 - m_Z;   // pFrame = 当前方向第一帧
m_Image[5]->DrawAlpha(X, Y, m_EffectFrame, 0);
```

即标志图片的中心点放在 NPC 身体第一帧顶边上方 25 像素处。`m_EffectFrame` 每个身体动画帧间隔
（`m_Interval`）加 1，到图片帧数归零（`KmObj.cpp:441-457`）。四个图片均为 80×80、10 帧，中心
(39,62)（`任务标志1.Img` 为 (38,61)），已解出为 `assets/ui/tasks/{offer,near_level,question,vip_question}_marker_f000-009.png`。

## 重制版实现

- **服务器**（`server/crates/server/src/npc_task_marks/`）：启动时从 `data/tasks/task_presentation.json`
  （由原版 TaskNPC.ini / VIP.ini / Task\*.txt / .npc 分解）读取并校验四张表，读不到即拒绝启动。
  每个连接在 `SessionLoopHooks::before_event` 里观察（地图、等级、`task_state.transition_seq`、任务记录条数），
  任何一项变化（含登录、换图、接/交任务、升级）都按上面的规则对当前地图所有 NPC 名字重新计算，
  推送一帧完整的 `S2cNpcTaskMarks`。
- **协议**（`schema/protocol/npc_task_mark.fbs`，`AnyS2c` 末尾追加 `S2cNpcTaskMarks`）：
  `map_id` + `[NpcTaskMark { name, kind }]`，`kind` 为 Offer / NearOffer / Question / VipQuestion。
  只走 FlatBuffers，属于 fbs-only 帧（`is_world_snapshot_frame`）。
- **桌面 Bevy 客户端**：`runtime/inbox/npc_task_marks.rs` 保存最新列表；
  `game_render/actors/task_mark/` 对存活的对话类 NPC 按原版公式定位并播放 10 帧动画。
- **网页版**：`导航` 页的"附近NPC"和"本地图NPC"列表在名字前显示 `!` 或 `?`。

### 与原版的细微差别

- 原版升级时只重跑 `CanTask`，不重建 `m_TaskNpc`，所以 VIP 问号要到下一次 `Update` 才按新等级消失；
  重制版升级时整体重算，立即生效。
- 标志按 NPC 名字下发，只覆盖当前地图 `.npc` 中摆放的 NPC；脚本临时刷出、不在 `.npc` 中的 NPC
  不显示叹号（原版对任意 `m_NpcList` 中的 NPC 都会判定叹号）。
