# 本地优先与预计算：审计和计划（2026-12-11）

**规则（owner，2026-12-11）**

- 能本地加载的都本地加载。
- 服务器下发的数据尽量小。
- WASM 运行时能不算的，就提前算好（构建时或启动器安装时）。

**优先级（owner）**：先优化桌面版（Electron）。网页版用的人少，能用就行。

**分工**

- 不在本文范围：
  - 角色图片：PR #133 已做 XSF。
  - 地图图片：`xlqy-mapxsf` 在做。
  - 每帧 CPU 和启动编译：`xlqy-frame-cpu` 在做。
- 本文范围：
  - 服务器流量；
  - 哪些数据可以放到本地；
  - 非图片的预计算；
  - 桌面版和网页版代码怎么拆开。

## 0. 结论

1. **网络流量很小，不是卡顿的主因。**
   - 站着不动：0.06 KB/s。
   - 打怪：0.2 KB/s。
   - 在城里走动：约 6 KB/s。
   - 每条消息在客户端解码加应用只要几微秒。
2. **卡顿主要在客户端 CPU 和本地读文件。**
   - 在 M 系列 Mac 上，主线程站着不动也忙 42%，挂机时忙 72%（由 `xlqy-frame-cpu` 处理）。
   - 换图后约 1 秒 CPU 满载，主要是 `texSubImage2D`，也就是传图片（由 `xlqy-mapxsf` 处理）。
   - Electron 里每次读本地文件要 6–120 ms。开局前 15 秒读了约 1000 个文件。
3. **换图慢的大头是规则本身。** 七星符等「准备使用」本来就要 4 秒（`SOURCE_ITEM_PREPARATION_MS`，与原版一致）。收到 `S2cEnterMap` 之后，客户端只再花约 0.64 秒（Mac）。这 4 秒可以用来提前加载目标地图。
4. **最大的单笔流量风险是登录目录。** 如果服务器的目录和客户端安装的目录 hash 不一致（只更新服务器时就会这样），每次登录都要多下载约 1.9 MB（中文）或 2.16 MB（英文）。hash 一致时完全不发。
5. **城里走动时，NPC 列表每走 112×84 像素就整份重发一次。** 每份 4–7 KB，约 1 秒一次。其中约 65% 是本地已有的静态字符串。

## 1. 测量方法

- **环境**：
  - Electron 开发壳，离线模式，用本地服务器（与线上同一套代码）。
  - 语言 `zh-CN`，新角色，用新手大礼包升到 60 级。
  - Mac（Apple Silicon），不限速，不降频。
  - 服务器二进制和目录资源出自同一次构建，所以登录不带目录。
- **流量**：
  - 用 CDP 的 `Network.webSocketFrame*` 抓每一帧。
  - 先拆 `ENG1` 外壳，再按长度前缀重组。
  - 按 `AnyS2c` 类型统计字节数和条数。
  - 没有改服务器代码。
- **CPU**：
  - 用 CDP 的 `Profiler` 采样，间隔 200 µs。
  - 发布版 WASM 没有函数名，所以只统计忙碌率和时间线。
- **解码**：
  - 用本机原生发布版跑 `xlqy_wire::decode_s2c` 和 `apply_s2c_to_world`。
  - 输入是抓到的真实帧和打包好的地图 `.fbs`。
  - 估计 WASM 慢 1.5–3 倍。
- **读文件**：页面里的 `performance.getEntriesByType('resource')`。

测量脚本只放在本地临时目录，没有提交。

## 2. 服务器 → 客户端流量

### 2.1 各场景

| 场景 | 时长 | S2C 条数 | 字节 | 速率 | 主要消息 |
|---|---:|---:|---:|---:|---|
| 登录到进图（目录 hash 一致） | 8.3 s | 25 | 32.6 KB | – | WorldSnapshot 13.2 K，EnterMap 5.1 K，SkillList 4.2 K，Inventory 3.3 K，NpcTaskMarks 2.9 K，AssistantSnapshot 1.5 K |
| 登录到进图（hash 不一致） | 8.8 s | 27 | **2.19 MB** | – | **S2cCatalogue 2,157,724 B**（en；zh 为 1,898,900 B） |
| 杭州城站立 | 30 s | 30 | 1.9 KB | 0.06 KB/s | 只有 Heartbeat（64 B/s） |
| 杭州城走动 | 20 s | 93 | 121 KB | **5.9 KB/s** | **NpcVisibility 22 条，113.5 KB（单条最大 6.7 KB）**，MoveResult 49×52 B |
| 打开背包、技能、任务、角色面板 | 各 4 s | 0 | 0 | – | 纯本地 |
| 和仓库管理员对话 | 5–8 s | 12–29 | 8.7–26 KB | – | DialogueNode 2.6 KB（en 6.9 KB），走过去时的 NpcVisibility |
| 打开仓库 | 5 s | 2 | 0.4 KB | – | TaskPanel，DialogueNode |
| 打开商店（酒楼伙计） | – | 1 | 1.1 KB | – | S2cShopList |
| 换图（七星符） | 9.5 s | 52 | 24.6 KB | – | EnterMap 4.4 K，Inventory 2×3.3 K，NpcChanged 11×480 B |
| 打怪（七星洞二层） | 40 s | 62 | 8.7 KB | 0.21 KB/s | ActionResult 16×288 B，Heartbeat |
| 挂机 | 60 s | 62–80 | 4.0–11.1 KB | 0.06–0.18 KB/s | NpcChanged 12×480 B，ActorMotionPlan |

**排行榜**没有测：只能点界面打开。它的数据是 10 行动态数据，量很小。

### 2.2 换图时间线（七星符）

| 时刻 | 事件 |
|---:|---|
| 0 ms | C2sUseItem |
| 48 ms | ActionResult 和 SkillPresentation（聚气效果开始） |
| 3.2–3.7 s | S2cEnterMap、Inventory、TaskSnapshot 等一起到达 |
| +0.64 s | 地图 ready |
| 之后约 1 s | CPU 100%，主要是 texSubImage2D |

0 到 3.2 s 这段是原版的 4 秒准备时间。这段时间里客户端已经知道要去哪张图，但什么都没加载。

### 2.3 大消息里有多少是静态数据

**S2cNpcVisibility / S2cEnterMap 中的 NpcView**

- 一份杭州城走动时的 NpcVisibility：22 个 NPC，6,668 B，其中字符串 4,345 B，每个 NPC 197 B。
  - `template_id` 968 B，`id` 924 B，`chr_file` 804 B，`spawn_id` 770 B，`name` 329 B。
  - 5 个空字符串字段（menpai、sale_ad、owner_name、guild_name、guild_title），每个 110 B。
- 固定 NPC 的模板、名字、chr、出生点，本地 `assets/maps/*.fbs` 和目录里都有。真正动态的只有：
  - 位置、方向、状态；
  - HP；
  - 少量玩家字段。
- 同一条消息内的重复字符串去重后可以省：
  - 杭州城 NpcVisibility 14%；
  - 进杭州城的 EnterMap 12%；
  - 进七星洞（同类怪多）的 EnterMap 25%。

  这一步不改协议。
- 重发频率：`SOURCE_NEAR_REFRESH_X/Y` = 112×84 像素。这个阈值是为了支持 50% 缩放。走动时约每秒一次，每次是全量替换。

**其他消息**

| 消息 | 大小 | 问题 |
|---|---:|---|
| S2cCatalogue | 1.9 MB | 已有本地资源和 hash 跳过机制，但 hash 不一致时没有兜底 |
| S2cDialogueNode | 0.3–2.6 KB | 对话正文和选项是全文。可改成发脚本文本 id 加变量，但次数少，收益小 |
| S2cShopList | 1.1 KB | 商品表是静态的（只有库存和价格可能变），可改成只发 shop_id 加差异。收益小 |
| S2cInventory | 3.3 KB | 每次用一个物品就整份重发（换图时发 2 次）。可改成增量 |
| S2cNpcTaskMarks | 2.9 KB | 任务变化时整张地图重发。可改成增量 |
| 登录 | 约 10 KB | WorldSnapshot 和后面的 EnterMap、SkillList、Inventory 内容重复 |

## 3. 预计算：非图片部分

### 3.1 数据解析（原生发布版，单次最好成绩）

| 项目 | 大小 | 解码 | 应用到 world | 结论 |
|---|---:|---:|---:|---|
| 登录目录 zh-cn | 1.9 MB | 3.6 ms | – | 每次登录一次，不值得再做 |
| 杭州城地图 `.fbs`（9,495 个物件） | 1.05 MB | 1.27 ms | – | 不值得 |
| 最大地图 江陵府 | 1.63 MB | 1.97 ms | – | 不值得 |
| 全部 92 张图 | 29 MB | 合计 35.5 ms | – | – |
| NpcVisibility | 6.7 KB | 0.013 ms | 0.009 ms | 不值得 |
| WorldSnapshot | 13 KB | 0.029 ms | 0.007 ms | 不值得 |
| NpcChanged | 480 B | 0.001 ms | 0.001 ms | 不值得 |

结论如下：

- `.fbs` 解析、目录解析和消息解码在 WASM 里也只是毫秒级，不是瓶颈。
- 地图的 `blocked` 集合打包后已经是空的。
- 障碍网格已经是预编译好的 `obstacle_classes` 字节。
- 运行时没有 JSON：Electron 从不提供 `.json`。

### 3.2 读本地文件（Electron，不是网络）

| 文件 | 次数 | p50 | p90 / 最大 |
|---|---:|---:|---:|
| 杭州城地图 `.fbs`（1 MB） | 1 | 103–123 ms | – |
| 七星洞地图 `.fbs` | 1 | 6.7 ms | – |
| 目录 `catalogue/zh-cn.fbs`（1.9 MB） | 1 | 18 ms | – |
| 技能图标 `skills/*_icon.png` | 约 340（启动时一次性全取） | 14 ms | 41 / 56 ms |
| 界面图 `ui/game-hud`、`hurt-numbers`、`cursors`、`tasks` | 81 / 41 / 27 / 20 | 6 ms | 36 / 57 ms |
| 场景物件 `img/*.png` | 169 | 3 ms | 6 ms |
| XSF 包 `.xsp` | 34 | 10 ms | 15 ms |
| 前 15 秒总计 | 975–1056 次 | | |

每次读文件都要走这一整条链路：

1. `window.fetch`；
2. 主进程的 `protocol.handle`；
3. `realpath`；
4. 两次 `stat`；
5. `readFile`；
6. 跨进程拷贝；
7. 拷贝进 WASM。

文件多、同时取的时候会排队。技能图标和 UI 小图既不属于 XSF，也不属于 mapxsf，现在没人负责。

### 3.3 启动（离线桌面版，首次运行）

| 时刻 | 事件 |
|---:|---|
| 0 | 壳启动 |
| +1.74 s | 本地服务器可连接。其中任务 IR 0.55 s，生成 66,924 个实体 0.47 s，编码目录 0.22 s |
| +2.0 s | 页面开始输出日志（WASM 编译加 Bevy 初始化） |
| +2.75 s | 目录装好 |
| +2.94 s | 地图 `.fbs` 装好 |
| 热重载 | 到地图 ready 1.84 s |

服务器不在关键路径上：它比页面先好。WASM 编译缓存和索引解析由 `xlqy-frame-cpu` 处理。

## 4. 优先级列表（按桌面收益排序）

「改协议」= 所有客户端必须在同一个版本里一起更新。

| # | 改动 | 预期收益 | 工作量 | 风险 | 改协议 | 负责 |
|---|---|---|:-:|:-:|:-:|---|
| 1 | 服务器编码 NpcView 等消息时用 `create_shared_string`，同一帧内去掉重复字符串 | NPC 类消息 −12%～−25%（城里走动约 −0.8 KB/s，怪多的图更多） | S | 低（读法不变，旧客户端照常） | 否 | 本 worktree，先做 |
| 2 | 登录目录兜底：客户端把收到的 in-band 目录按 hash 缓存下来（桌面也存），下次登录报这个 hash。发版检查：服务器目录 hash 必须等于安装包里的资源 hash | hash 不一致时，每次登录省 1.9 MB（慢线路上省几十秒） | M | 中（登录路径） | 否 | 本 worktree，第二个做 |
| 3 | 换图提前加载：一开始「准备使用」就加载目标地图（`.fbs`、小地图、图块）。传送物品到目标图的对照表在构建时从物品脚本生成；传送点已有 `prefetch_map` | 换图后的 0.6–1 s 尽量藏进 4 s 准备时间 | M | 低 | 否 | 和 `xlqy-mapxsf` 一起 |
| 4 | 桌面版直接读文件：加 preload 和 contextBridge，暴露 `readContent(相对路径)`（主进程做路径检查后 `readFile`），或者把地图和目录打成一个包、启动时整包读取 | 大文件每次 100 ms → 约 5 ms（估计）；小文件不用排队 | M | 中（Electron 安全设置不能放松） | 否 | 待定 |
| 5 | 安装时把技能图标和 UI 小图打包（做法同 XSF） | 启动时约 600 次读文件 → 几次 | M | 低 | 否 | 待定（属于图片，但目前没人负责） |
| 6 | NpcVisibility 改成增量：只发新进入和离开的；固定 NPC 只发出生点序号加动态字段，静态部分从本地 `maps/*.fbs` 取（构建时给 `MapNpcPlacement` 加 spawn 序号、chr、方向，向后兼容） | 城里走动 5.9 KB/s → 小于 1 KB/s（−85%～−90%，估计）；全屏、小缩放时固定 NPC 也不会在边上突然冒出来 | L | 中（要守住原版「更新附近」语义） | **是** | 只出计划，时间由协调者定 |
| 7 | 登录协商桌面能力：C2sLogin 加 `client_caps`（追加字段）；Web 和 Godot 不再冒充 `OnlineClient::Desktop` | 是第 6 项之类桌面专用选项的前提 | S | 低 | **是**（追加字段） | 和第 6 项同一个版本 |
| 8 | Inventory、NpcTaskMarks 改增量；登录时去掉 WorldSnapshot 里的重复部分 | 每用一次物品约 −3 KB；登录约 −10 KB | M | 中 | **是** | 低优先 |
| 9 | 离线桌面服务器启动：直接读已导出的目录，不再编码；任务 IR 和实体生成也预先编成二进制 | −0.22 s；全做约 −1.2 s（但现在不在关键路径上） | M | 低 | 否 | 低优先 |
| – | 每帧 CPU（站立 42%，挂机 72%）、WASM 编译缓存、启动索引解析 | 最大 | – | – | 否 | 由 `xlqy-frame-cpu` 处理 |
| – | 地图图块、物件、小地图解码 | 换图后的 1 s 满载 | – | – | 否 | 由 `xlqy-mapxsf` 处理 |

**不值得做的**：

- 预解析地图 `.fbs` 和目录（≤ 4 ms）；
- 消息解码（微秒级）；
- 对话文本改成 id（量小、次数少）。

## 5. 桌面版和网页版代码怎么拆开

### 5.1 现状：缠在一起的地方

- **同一个 WASM 包。**
  - Electron 和网页加载同一个 trunk 发布包（`client/src/platform/web/*`）。
  - 没有 `desktop` cargo feature。
- **桌面版只靠 URL 参数识别。** `desktop/electron/main.js:446-481` 给页面加这些参数：
  - `desktop-shell=electron`（只有关窗和切换模式用到）；
  - `asset-store=off`；
  - `asset-xsf=on`。
- **`asset-store=off` 被当成「本地磁盘」用。** `package_source/stream.rs:76,202,254` 拿它决定：
  - 并发数（48 还是 16）；
  - 关不关 IndexedDB；
  - 跳不跳过内容索引。

  但 Electron 的远程资源模式也会设这个参数，所以远程模式也被当成了本地。这是个错误。
- **桌面也走网页那一套 CDN 逻辑。** `package_source/{fetch,stream_io,packed,store}.rs` 管重试、镜像、Pages 包、IndexedDB 和进度条。桌面不需要这些，但仍然经过 `fetch` 和 `stream`。
- **XSF 和地图 `.fbs` 是桌面本地文件，但也通过 HTTP 形式的 `stream::file` 去取。** 代码在 `package_source/xsf.rs`、`map.rs`。
- **页面拿不到任何桥接。** Electron 没有 preload、`ipcMain` 和 `contextBridge`，所以页面不能直接读文件。
- **登录分不出客户端类型。** 登录总是发 `OnlineClient::Desktop`：
  - 网页：`web/mod.rs:164`；
  - Godot：`godot-client/src/net/`。

  服务器分不出桌面、网页和安卓。
- **已有一条直接读文件的路径，但 Electron 没用。** 原生构建的 `platform/native/local_assets` 会直接读 `assets/`。

### 5.2 建议的拆法

| 步骤 | 内容 | 工作量 |
|---|---|:-:|
| A | 加一个运行时平台枚举 `Platform::{Desktop, Web}`，由 `desktop-shell` 决定。`stream.rs` 里所有用 `asset-store=off` 冒充「本地」的地方改用它。顺便修好远程模式 | S |
| B | 在 `package_source` 里加 `LocalContent` 后端：没有重试、镜像、ledger、IndexedDB 和进度条，按平台选用。网页继续用 `stream_io` | M |
| C | Electron 加 preload 和 contextBridge 的只读接口 `readContent`。主进程做路径检查。`sandbox` 和 `contextIsolation` 都保持开启。B 的后端用它，不再走 `protocol.handle` | M |
| D | 登录时报真实的客户端类型，加上 `client_caps`。之后的桌面专用协议选项都挂在这里 | S（改协议） |
| E | 加 cargo feature `desktop`，桌面包里编译掉网页专用代码（packed v2、IndexedDB、CDN 重试）。WASM 更小，编译更快。打包时要构建两次 | M |
| F | 安装时的准备都放在启动器里（XSF 已有，以后加 UI 包和地图包）。客户端靠各自的 `index.txt` 发现（沿用 XSF 的做法） | 每类 S–M |

推荐顺序：A → B → C，然后按需做 F；D 跟着第 6 项走；E 最后做。

## 6. Android（Godot）

- Godot 客户端共用 `core`、`app`、`wire`、`movement`，以及 `package_assets` 的 `stream`、`content_index`、`memory`。
- 第 1 项只改服务器，Godot 自动受益。
- 第 2 项的目录缓存在 Godot 上要用自己的存储实现一份。
- 第 6、7、8 项改协议，Godot 的解码要在同一个版本里一起改。
- Godot 也冒充 `OnlineClient::Desktop`，第 7 项一起改正。
- 第 4、5 项和 5.2 的 A–E 只影响 Electron，不影响 Godot。第 5 项的打包格式以后 Godot 也可以复用。

## 7. 推荐顺序

1. **第 1 项**（共享字符串）：只改服务器，S，马上做。
2. **第 2 项**（目录兜底和发版检查）：不改协议，防止最坏情况。
3. **5.2 的 A**，再做 **第 4 项 / 5.2 的 B、C**（桌面直接读文件）。它们是第 3、5 项的基础。
4. **第 3 项**（换图提前加载）和 **第 5 项**（UI 和图标包）：和 `xlqy-mapxsf` 对齐后再做。
5. **第 6、7 项**（NpcVisibility 增量和登录能力协商）：一起进一个需要所有客户端同时更新的版本，时间由协调者定。
6. 第 8、9 项：有空再做。

## 8. 进展

- **第 1 项**：PR #139，已合并。
  - 实测（用同样的帧重新编码）：
    - 城里的 NpcVisibility：6,668 → 5,756 B（−14%）；
    - 进七星洞二层的 EnterMap：4,384 → 3,284 B（−25%）；
    - NpcChanged：480 → 448 B（−7%）。
  - 桌面实跑：NPC 类消息共 −12.7%。
- **第 2 项**：PR #141。
  - 桌面 en 版，服务器目录和安装的资源不一致时，第二次登录从 2.19 MB 降到 34 KB。
- **第 4 项 + 5.2 的 A–C**（桌面直接读文件）。
  - Electron 加了 preload（`preload.js`）：`window.xlqyDesktop.readContent(路径)` 和 `readContentBatch(路径列表)`。
    主进程（`content_bridge.js`）只回答游戏页面主框架的请求，只读 `content/assets` 里的普通文件：
    不解码百分号，拒绝 `..`、绝对路径、反斜杠、冒号、控制字符、跳出根目录的符号链接、JSON 和超过 64 MiB 的文件。
    `contextIsolation`、`sandbox` 保持开启，不暴露任何 Node 接口。
  - 平台信号：页面参数 `asset-source=local|remote`（和 `desktop-shell=electron` 一起），客户端 `runtime_config::platform`。
    `asset-store=off` 只管 IndexedDB。远程资源模式改成和网页一样读内容索引、并发 16（以前被当成本地）。
  - 客户端 `package_source/local_content.rs`：本地内容不走 `fetch`、重试、镜像、内容索引；同一 JS 回合的读取合并成一次批量 IPC。
    没有 bridge 时照旧走 `fetch`。网页版不变。
  - 实测（Mac，离线，真实美术，同一页面同样的文件）：

    | | protocol fetch | bridge |
    |---|---:|---:|
    | 小文件顺序读 p50（1× / 4×） | 1.8–2.4 / 96–100 ms | 0.3 / 32–34 ms |
    | 杭州城 `.fbs` 1 MB（1× / 4×） | 9–10 / 137–159 ms | 1.2–1.3 / 35–36 ms |
    | 200 个图标并发（1× / 4×） | 47–51 / 142–169 ms | 7.4–7.6 / 33–35 ms |
  - 启动（每组 3 次的中位数，从启动壳算起；4× 降频在 CDP 连上之后才生效）：

    | | 之前 1× | 之后 1× | 之前 4× | 之后 4× |
    |---|---:|---:|---:|---:|
    | 进入游戏后杭州城地图 ready | 4.27 s | 2.74 s | 8.02 s | 6.56 s |
    | 其中「进入游戏 → 地图 ready」 | 0.96–1.06 s | 0.54 s | 3.86–4.00 s | 2.75 s |

    登录界面（约 1.2 s / 3.0 s）没有变化：它只读约 55 个文件，耗时在 WASM 启动。
    前 15 秒的读文件次数基本不变（910 → 843），第 5 项负责减少次数。
- **第 5 项**（安装时小文件包 XSB）。
  - 启动器在 XSF 之后（同一个「正在优化图片」阶段，同样的取消规则）把小文件原样拷进包（`content/assets/xsb/`）：
    技能图标一个包、技能特效每套帧一个包（含冷却动画）、`ui/<区域>` 每个区域一个包（≤ 64 KiB 的 PNG）。
    真实内容：5,568 个文件，279 个包，37.7 MB，1.1 s。安装后的检查和重做见
    [desktop-smoothness.md](../desktop-smoothness.md)「图片包的检查」；修复替换过文件也重做（包里是旧文件的拷贝）。
  - 客户端（只在桌面本地内容）先读 `xsb/index.txt`；列出的文件第一次被请求时整包读一次，成员全部放进内存 LRU，
    包本身不保留；没列出的文件和坏包都退回单文件。成员字节与原文件完全一致，解码方式也不变，所以像素逐字节相同
    （样例测试，以及对全部 5,568 个真实成员逐字节、逐像素比较的本地测试）。
  - 技能音效（`.wav`）仍由 `<audio>` 按 URL 播放，不走这条路（每次启动约 14 次）。
  - 实测（每组 3 次中位数）：

    | | 之前 1× | 只直读 1× | 直读 + 包 1× | 之前 4× | 直读 + 包 4× |
    |---|---:|---:|---:|---:|---:|
    | 前 15 秒读文件次数 | 910 | 843 | 247 | 913 | 295 |
    | 登录界面读文件次数 | 54 | 55 | 7 | 54 | 7 |
    | 进入游戏后杭州城地图 ready | 4.27 s | 2.74 s | 2.60 s | 8.02 s | 6.70 s |
    | 七星符换图（切图 → ready） | 0.63 s | – | 0.65 s | 2.63 s | 2.39 s |
    | 七星符换图读文件次数 | 100–142 | – | 69–72 | 100–103 | 69 |
    | 打开技能面板：读文件 / 最长帧 | 2 / 19 ms | 2 / 19 ms | 2 / 19 ms | 2 / 52 ms | 2 / 52 ms |

    技能面板的图标启动时已经全部读好，打开面板本来就不读文件。
