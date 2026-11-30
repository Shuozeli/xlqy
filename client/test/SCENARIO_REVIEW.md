# Console Command 场景 E2E

运行完整场景集：

```bash
cd client/test
pnpm run scenario-review
```

运行指定场景：

```bash
XLQY_SCENARIOS=walk-10s,cast-skill pnpm run scenario-review
```

缩短走路根因探针（完整回归仍使用默认 10 秒）：

```bash
XLQY_SCENARIOS=walk-10s XLQY_WALK_DURATION_MS=3500 XLQY_WALK_CAPTURE_MS=250 pnpm run scenario-review
```

功能回归可以降低视觉截图密度；10 ms 动画证据仍使用默认值或显式设为 10：

```bash
XLQY_WALK_CAPTURE_MS=500 XLQY_SKILL_CAPTURE_MS=100 pnpm run scenario-review
XLQY_SCENARIOS=cast-skill XLQY_SKILL_CAPTURE_MS=10 pnpm run scenario-review
```

## 驱动契约

- 游戏行为只能通过 `window.xlqy_cmd(command)` 触发，禁止鼠标点击。
- 服务端和客户端逻辑时钟必须同时 pause/advance/resume。
- 走路、技能、NPC 对话和任务使用真实 WebSocket + FlatBuffers 链路；不注入运行时 fixture。
- 对话响应只能使用最近一次 `S2cDialogueNode` 下发的 interaction、node 和 choice capability。
- 每一帧保存逻辑时间、预测/确认位置、动作、VFX、对话、任务、背包、完整 UI state、UI 文本投影、客户端持有的服务端权威快照和打开窗口。
- 报告保存全部带 `[fbs]` 标记的控制台协议事件，不再只截取移动事件。
- 失败场景仍须生成报告与最后一帧，不得因超时而丢失诊断证据。

## 默认场景

- `walk-10s`：向 typed map 中心寻路，100ms 一帧，持续 10 秒。
- `cast-skill`：释放 `道家/符术/001`，10ms 一帧，持续 2 秒。
- `npc-dialogue`：命令寻路接近 NPC，以 runtime entity ID 交谈并响应一次。
- `task-flow`：遵循真实 onboarding visibility，找到当前出生区域可见的新手指导员，完成 capability-bound 对话，并精确断言 `【启缘篇】` 出现在任务窗口。随机出生点没有下发指导员时，用新的隔离角色重试并把每次 setup 记录进报告。
- `task-onboarding-reconnect`：通过同一正式对话链路接取 `【启缘篇】`，截图并保存状态，然后重载 WASM/重连服务端，断言任务完整结构保持一致。
- `task-newbie-kill-objective`：按对话选项的语义文本选择“新手任务 → 消灭害虫 → 需要”，走原版 trap 传送到严老汉，再正式接取任务并断言 `花蝴蝶 0/20` 击杀目标。单选“继续”可自动推进，多选节点找不到目标文本时 fail closed。

`report.json` 是 test-only observability 输出，不属于生产游戏数据 serving。
