# 快捷键与聊天 HUD 原版行为契约

本文是 Web 客户端实现与测试的行为来源。坐标以原版 800x600 逻辑画布为准；
渲染仍由 egui 的 screen-space 层负责，不能把聊天或快捷键状态放回世界渲染层。

## 原版证据

- `archive/xlqy2/GameClient/Src/GameMain.cpp`：`KmGame::OnKeyDown` 的全局快捷键。
- `archive/xlqy2/GameClient/Src/Status.cpp`：底栏控件坐标、提示文字、频道、输入焦点与发送。
- `archive/xlqy2/GameClient/Src/ChatLog.cpp`：聊天日志格式、发送者点击和最多 1000 行。
- `archive/xlqy2/GameClient/Src/SystemLog.cpp`：独立系统日志区域、三行窗口和滚动条。
- `archive/xlqy2/GameClient/Src/ChatMenu.cpp`：Ctrl+发送者点击与 40x60 玩家菜单。
- `archive/xlqy2/GameClient/Src/ChatBoxLog.cpp`、`NameBoxLog.cpp`：消息和目标输入历史。
- `archive/xlqy2/GameClient/Src/ChannelMenu.cpp`：频道选择与频道过滤是两个独立状态。
- `archive/xlqy2/GameClient/Src/Emote.cpp`：聊天表情功能已按用户决定整体移除（2026-11-15，有意偏离），不再作为契约来源。

## 全局快捷键

| 按键 | 原版语义 | Web 事件 |
| --- | --- | --- |
| F1-F10 | 施放对应快捷技能 | `QuickSkill(0..9)` |
| 1-5 | 使用底栏可见快捷物品 | `QuickItem(0..4)` |
| A/E/R/S/T/N/Y/W/B/D/O/F/L/P | 状态/装备/交易/技能/任务/NPC查询/任务查询/交互/摆摊/组队/设置/好友/生活/帮派 | 对应 typed window event |
| Z | 直接打坐 | `Rest`；不打开动作菜单 |
| Q | 上下坐骑 | `Mount` |
| K | 打开仙侣助手 | `ToggleWindow(Assistant)` |
| Ctrl+K | 启动或停止仙侣助手 | `Autoplay`；不切换助手窗口 |
| V | 打开或关闭聊天窗口（原版没有这个窗口，见 `docs/design/chat-popup.md`） | `ToggleWindow(Chat)` |
| G | 藏珍阁 | `OpenCashShopMenu` |
| M | 世界地图 | `ToggleHudPopup(WorldMap)` |
| C | 显示或隐藏小地图 NPC | `ToggleSystemOption(MinimapNpcs)` |
| Space | 自动拾取/交互 | `Interact`；不能复用为脱战 |
| Tab | 聊天框无焦点时显示/隐藏小地图 | `ToggleSystemOption(MinimapVisible)` |
| PageUp/PageDown | 人物原地转向 | 本地 Walker 朝向 +/-1 |
| Esc | 依次取消 modal、手持物、手持技能；否则打开退出菜单 | typed cancel/exit event |

`X` 的原版语义是“总是跑步”，但当前 Web 移动协议只实现 Run，没有 Walk/Run
双态；在移动层具备该双态之前，不伪造一个无效果的开关。原版 `1..7` 会进入
QuickItem 分支，但原版底栏及当前权威快栏协议只有 5 个可见物品格；Web 只暴露
1..5，直到协议出现第 6、7 格的来源数据。

## 聊天底栏

- 目标框 `(116, 578, 60, 15)`，最多 18 个字符，仅私聊发送时使用。
- 消息框 `(183, 578, 320, 15)`，最多 78 个字符。
- 频道：公/区/近/队/帮/私，对应 Alt+1..Alt+6。
- Enter：消息框无焦点时只聚焦；有焦点时发送。启用“单句聊天”后发送成功即失焦。
- Tab：当目标框或消息框有焦点时在两者之间切换，不切换小地图。
- 频道选择与过滤必须分离：选择态黄、启用但未选白、被过滤灰。
- 频道提示必须为 `世界频道[ALT+1]` 至 `私聊频道[ALT+6]`。
- 控件提示必须为：频道开关、回车、字体颜色、删（原版的表情图标按钮已移除）。
- 空消息不发送；私聊目标为空不发送，并保留草稿供用户修正。
- 世界、区域、附近消息不得连续重复；世界最低 20 级，区域最低 10 级。
- 队伍和帮派频道必须分别存在队伍、帮派上下文；最终权威校验仍由服务端负责。
- 聊天消息与系统消息分区呈现；系统频道不应用用户选择的聊天颜色。
- 普通点击发送者不改变私聊目标；Ctrl+左键选择私聊目标，Ctrl+右键在鼠标位置打开
  `40x75` 菜单，依次为私聊、好友、屏蔽、组队、申请。前四项即原版 `ChatMenu.cpp`；原版「组队」
  打开 `SeeTeam.cpp` 看对方队伍，再选「邀请加入」或「申请加入」。我们没有 SeeTeam 窗，
  「组队」直接邀请（服务器在你没有队伍时按原版「新建队伍」先建队），「申请」= SeeTeam 的
  「申请加入」，向对方（须为同图队长）申请入队。
- 聊天区为 `(0,390)..(490,479)` 的七行窗口；系统区为
  `(0,491)..(490,522)` 的三行窗口，两区各自保存滚动位置和滚动条。
  3.0 起系统区默认六行，可以改成 3 到 12 行，聊天区跟着上移（有意偏离）。
- GM 消息位于聊天区上方 `y=378`，使用橙色，不混入系统消息。
- 右键目标框打开 `(115,438,65,140)` 的目标历史；右键消息框打开
  `(182,438,325,140)` 的消息历史。历史忽略空项、去重并把最近使用项置顶。
- 私聊本人发出的格式为 `【私】你对<目标>说：<正文>`。
- 清空必须先出现 `确定要清空聊天记录和系统信息吗？`。
- 没有表情面板（有意偏离，2026-11-15 用户决定整体去掉聊天表情）。原版表情代码是 `#` + 两位
  十六进制（`KmImgEmote::GetImgIndex`，大小写都算，如 `#1E`），由 `KmRichText`/`DrawEmote` 画成
  表情图；`/hi`、`/bye` 等 `emote.ini` 文字表情来自 Alt+右键表情菜单（`EmoteMenu.cpp`），同样不做。
  2026-11-18 起聊天窗口把玩家输入的每个字符按原样显示为纯文字：`#1E` 显示为 `#1E`，不再画图、
  也不再吞掉（之前的做法会把 `#12号` 之类的正常文字删掉）。客户端与服务端都不解析表情代码。

## HUD hover 提示

所有可交互 HUD 元素都必须有可见的原版风格提示，而不只是语义树中的热键文字。
提示使用深色底、浅金边、浅色字。至少覆盖：18 个动作按钮、助手按钮、5 个
快捷物品、10 个快捷技能、三个小地图按钮、六个频道和五个聊天控件。

## 测试口径

1. Rust 单元测试按 Arrange-Act-Assert 验证每个映射与 reducer 分支。
2. 浏览器 E2E 使用独立 Chrome CDP profile 与 Pwright；不得使用 Codex 内置浏览器。
3. 浏览器测试使用真实 CDP keyDown/mouse/keyUp 序列，验证普通右键不会打开菜单、
   Ctrl+右键会按指针坐标打开菜单，并覆盖私聊、好友、屏蔽、组队和输入历史回填。
4. 测试逐字段断言 800x600 逻辑坐标，避免依赖 JSON 对象字段顺序，并保存 lossless
   PNG snapshot。

## 本轮缺陷与验收

- `S2cPlayerSit` 必须由 Web FlatBuffers 解码器转换成 typed actor event；遗漏该分支会让
  服务端已经确认打坐、客户端却没有切换动作。
- 本地按 Z 后应立即进入打坐表现，随后由服务端事件确认；打坐是持续状态，直到 Run 或
  Stand 才结束，不能按一次性 1.4 秒动作处理。
- HUD 提示框必须以当前 tooltip UI 的实际矩形为绘制原点；使用画布零点会把提示错误地
  画到左上角。
- Pwright 对 canvas 输入必须发真实 key event；DOM `insertText` 不能证明 egui 收到了键盘
  事件。

release 验收命令：

```bash
cd client
CARGO_INCREMENTAL=0 cargo test --release -p xlqy-core --test chat --test coverage_contract
CARGO_INCREMENTAL=0 cargo test --release -p xlqy-wire
CARGO_INCREMENTAL=0 cargo test --release -p xlqy-bevy
env -u NO_COLOR CARGO_INCREMENTAL=0 trunk build --release \
  --dist dist-hotkeys-chat --public-url /xlqy-hotkeys-chat/
```

生产浏览器验收由 `server/crates/server/tests/production_e2e.rs` 中的
`production_hotkeys_chat_browser_flatbuffers_e2e` 驱动
`client/test/hotkeys-chat-pwright.sh`。测试只连接 loopback CDP
`http://127.0.0.1:9223`（Docker 无头 Chromium，`tools/e2e/headless-chrome.sh`），游戏页面和临时服务仍通过 Tailscale 地址访问。

双用户社交验收由同文件的
`production_chat_social_menu_two_browser_flatbuffers_e2e` 驱动
`client/test/chat-social-menu-pwright.sh` 和隔离会话配方
`client/test/chat-social-menu-peer.yaml`。
