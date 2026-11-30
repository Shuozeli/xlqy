# 兑换助手与启动勾选框：原版状态契约

这是尚未完成的原版一致性缺口，不是当前 Web 行为的说明。

## 原版可直接核对的步骤

1. 初始 `RunCheck` 未勾选；点击「开始兑换」只执行 `Assistant.cpp:16-20`：`m_Running = true`、`m_State = emSwapItem`，不修改 `RunCheck->Checked`。因此兑换在运行，但启动勾选框仍未勾选。
2. 此时用鼠标勾选启动框，`Assistant.dfm:1835-1842` 触发 `RunCheckClick`，`Assistant.cpp:49-76` 的 `Run()` 走勾选分支，将状态切回 `emNormal` 并继续运行普通助手。这不是「停止助手」。
3. 点击「停止兑换」只执行 `Assistant.cpp:22-26`，设 `m_Running = false`、`m_State = emNormal`，也不修改勾选框。普通助手原先是否勾选，会影响兑换前后显示；不能仅从 `m_Running` 或 `Exchanging` 推断源勾选状态。

## 当前 Web 差异与验证门槛

`client/src/screen_ui/assistant/window/controls.rs:118-145` 以 `server.can_stop()` 同时决定勾选显示和事件方向。`client/src/assistant/status.rs:67-69,176-177` 把 `Exchanging` 视为运行中，因此从空闲启动兑换后，UI 显示已勾选，点击发 `Run(false)`，而不是原版的 `Run(true)`。客户端红测：`source_exchange_started_from_idle_keeps_run_checkbox_unchecked`。

不能只更换 UI 标签便声称修复：`server/crates/server/src/assistant.rs:709-712` 在 `Exchanging` 收到普通 `AssistantStart` 会返回 `AlreadyRunning`。完成需要一个经服务端承认的兑换→普通助手原位转换，并让客户端勾选框保留源控制状态；测试要覆盖空闲→兑换→勾选启动、普通→兑换→取消勾选、兑换自然结束三个序列，同时检查运行身份与消息顺序。请勿用本地假状态掩盖服务端拒绝。
