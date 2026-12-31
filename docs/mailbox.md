# 邮箱（领奖系统，2026-11-30）

玩家反馈："御风台打完一层不知道奖励在哪掉""能不能像手游那样做个邮箱"。原来活动副本的奖励在通关那一刻直接塞进背包，
只在聊天栏留一行字，很容易错过。现在这些奖励先发到**邮箱**，玩家在邮箱里看到每一封奖励邮件并领取。

## 1. 哪些奖励走邮箱

| 来源 | 邮件标题 | 账本来源（领取时记为 `mail:<来源>`） |
|---|---|---|
| 灵兽谷 / 御风台通关 | `御风台（普通）通关奖励` | `wind_terrace.clear:difficulty=… grade=…`、`beast_valley.clear:…` |
| 通天塔首通 / 本周首通 | `首次到达通天塔第N层`、`本周首通通天塔第N层` | `tower.all_time_first:…`、`tower.first_clear:…` |
| 通天塔扫荡（补发首通） | `扫荡奖励（…）` | `tower.sweep:…` |
| 通天塔周结算宝箱、周排行 | `通天塔周结算（最高第N层）`、`通天塔周排行第N名奖励` | `tower.weekly_chest:…`、`tower.leaderboard:…` |
| 老玩家礼包码 | `老玩家回归礼` | `gift_code:batch=…` |

- 通关时只发邮件；每日奖励次数、活跃度、活动任务、赛季积分照旧在通关当时记，不等领取。
- 原版的 NPC 任务奖励、怪物掉落不走邮箱（原版行为不变）。
- 其他系统（活动、GM 补偿）以后可以用同一个入口发邮件：服务器 `mailbox::send_rewards`，
  或者给在线角色发 `DungeonSessionEvent::Mail`。

## 2. 规则（服务器权威）

- 每封邮件：标题、正文、发件人（活动大使）、到达时间、附件（物品、仙币、元神、元宝、随机镶嵌宝石、称号）、已读、已领取。
  没有附件的邮件一到就算"已领取"。
- **领取**一封或**一键领取**：通过唯一的发奖入口 `reward_grant::grant_reward` 发放，账本来源 `mail:<原来源>`，
  每周元宝上限、背包满时物品进鼠标/待拾取队列，都和别的奖励一样。发放失败（例如物品表里没有这个物品）
  时整封邮件原样保留，提示"领取失败，邮件保留，请整理背包后再试"。一键领取中途失败时，已领的保留，剩下的留在邮箱。
- **删除已读**：只删已读并且没有待领附件的邮件。
- **保留**：已领取的邮件保留 30 天；总数超过 100 封时先删最早的已领取邮件。**有附件没领的邮件永远不会被自动删除**，
  不会丢奖励。存档上限 1000 封（超出视为坏档，拒绝加载）。
- 存档：`PlayerState::mailbox`（`xlqy3_shared::mailbox::MailboxState`，`schema_version` 1，未知版本、乱序编号、
  没附件却未领取、数量为 0 的附件都按坏档拒绝）。2026-11-30 之前的存档没有这个字段，读出来是空邮箱。

## 3. 协议（`schema/protocol/mailbox.fbs`，只追加）

- `C2sMailboxRequest { action, mail_id }`：`Status`、`Read(id)`、`Claim(id)`、`ClaimAll`、`DeleteRead`。
- `S2cMailboxStatus { result, message, unclaimed, unread, mails[] }`：每个请求都回一份完整状态；登录时、
  收到新邮件时服务器也主动推送（HUD 按钮不用打开面板就能闪）。邮件按到达时间新的在前。
- 英文会话在发送边界本地化标题、正文、发件人和附件名（`i18n::panels`）。
- 不用 JSON：网络上只有 FlatBuffers 帧。

## 4. 界面

- 图标：Gemini（通过 `agy`）画的两张图，"有邮件"（信箱开着、信纸、金光）和"没有邮件"（信箱关着）。
  桌面端 `client/src/screen_ui/hud/mailbox_icons/`，手机端 `mobile/src/ui/world/mailbox/`。
- **桌面端**（`client/src/screen_ui/hud/mailbox_button/`、`client/src/screen_ui/mailbox/`、
  `client/crates/core/src/mailbox_window/`）：HUD 上 6 个 活动 快捷按钮正下方、左边对齐的 32×40 图标按钮，
  位置 `(anchor_left − 70, 141)`：小地图时 x=570，大地图 x=410，隐藏小地图 x=594，都在每日追踪（x 630）和队伍列表左边。
  有待领奖励或未读邮件时用"有邮件"图标，金色光晕按 HUD 时钟 1.2 秒一个周期闪烁（`blink_level`），右上角红色数字
  （待领封数，没有待领时是未读封数）；否则用"没有邮件"图标。点击切换邮箱窗口：左边邮件列表（每页 7 封，‹ › 翻页，
  未读、可领标记），右边正文、发件人和附件，"领取"、"兑换礼包码"（打开活动大使的输入框）、"一键领取"、"删除已读"，结果提示显示在窗口里；空邮箱显示"暂无邮件"。
  打开窗口发 `Status`，选中未读邮件发 `Read`。
- **手机端**（`mobile/src/ui/world/MailboxButton.tsx`、`mobile/src/panels/MailboxPanel.tsx`，facade
  `game/mailbox.rs` + `projection/mailbox.rs`）：菜单栏 日常 后面一个 44 px 图标按钮，同样两种图标；有信时金色光圈
  1.2 秒闪一次加红点（超过 99 显示 99+），系统开了"减少动态效果"时光圈常亮不闪。点开是邮箱面板（`data-panel="mailbox"`）：
  邮件列表（未读圆点、日期、附件标记）、点一封才显示正文和附件并标记已读，按钮 `data-action` 为
  `mail-claim`、`mail-claim-all`、`mail-delete-read`。领取请求在途时重复点击不会再发。

## 5. 测试

- `server/crates/shared/src/mailbox/tests.rs`：投递编号、清理规则、删除已读、坏档拒绝、旧存档、状态帧和请求往返。
- `server/crates/server/src/mailbox_tests.rs`：奖励进邮箱不进背包、领取只发一次且账本记 `mail:…`、一键领取、
  发放失败保留邮件、已读和删除。
- 客户端：`client/crates/wire/src/mailbox_tests.rs`、`client/crates/core/src/mailbox.rs`，以及桌面 HUD/窗口、
  facade 投影、手机面板各自的测试。
- 端到端（2026-11-30）：浏览器（Docker 无头 Chrome）邮箱流程 7/7、面板回归 43/43；Pixel 10a 真机（真实触摸）邮箱流程 8/8、
  面板 47/47、流程 18/18。邮箱流程：没信时不闪 → 调试路由发信 → 服务器推送，按钮闪 → 打开面板 → 点开邮件（已读）→ 领取，
  坐骑灵羽×4 进背包 → 不再闪。
- E2E：`--debug-simulation` 下 `POST /debug/simulation/mailbox/send?name=<角色>&item=<物品>[&count=&gold=&title=]`
  给在线角色发一封测试奖励邮件。
