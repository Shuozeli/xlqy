# 原版助手：读条中资源消失的浏览器验证

## 合同与来源

独立脚本 `assistant-resource-lost-target-pwright.py` 使用正常助手界面保存配置并启动助手。资源仅由隔离服的 debug-only `resources/showcase` 生成；读条开始后，`resources/clear` 是唯一删除夹具目标的操作。浏览器只通过专用 Chrome/CDP + Pwright 操作，脚本不调用内部助手 runtime。

| 助手活动 | source 交互 | index 0 名称 | 原版技能 | 角色动作 | ready_seconds |
| --- | --- | --- | --- | --- | --- |
| Gather | Gather | 并蒂莲 | 生活/采集 | 采集 | 5 |
| Mine | Dig | 初级矿藏 | 生活/挖矿 | 采矿 | 5 |
| Skin | Item 规则选中已死亡野兔；客户端投影 `corpse/passive_attack` | 野兔 | 生活/剥取 | 采集 | 5 |

这些名称、技能与时长启动时重新从 `data/gathering/catalogue.json` 和 `data/gathering/peeling.json` 核对。服务端 `replace_debug_resource_showcase` 用真实 source 表、模板、交互及确定性 `.../{mode}/000` ID 生成夹具。Skin 的 source 分类虽是 `Item`，服务端构造剥取尸体时保留野兔模板的 `passive_attack` 交互；客户端实体是 `corpse`、HP 0、state 8，脚本逐项核验。`clear_debug_resource_showcase` 只删除该前缀的行并广播 despawn，不会直接清掉 `pending_resource_action`。所以清除后、下一个时钟步前，脚本必须仍看见同一条读条与未变化的动作序列。

## 浏览器步骤与硬门禁

1. 在任何浏览器或 debug HTTP 修改之前，核验完整 MagicDNS 页面 URL、14827 后端、PID 的命令和 cwd、release SHA、Tailscale 监听以及服务进程命令行里的专用 SQLite 存储文件（`--storage-url sqlite:<绝对路径>`）。为每次运行建立新的 Pwright 工作目录和报告目录。
2. 创建新角色，通过助手 UI 只启用本轮资源活动；Gather/Mine 启用精确名称过滤。暂停服务端和客户端模拟时钟，安排 index 0 夹具，并要求主角、地图、目标和所有 actor 图像都已加载、无失败。
3. 通过助手 UI 启动，按 100 ms 推进到权威 `ActionResult(accepted, preparing)` 与客户端 5 秒读条。目标 ID、技能、角色动作和助手目标须对应同一 source 对象。读条 elapsed 必须小于 4 秒。
4. 在时钟未前进时调用一次 `resources/clear`。等待目标从权威同步的实体列表消失，并确认同一 cast ID、读条和动作序列仍保持。只有随后的一次 1 秒推进可以产生 `interrupted-by-action` 拒绝回执与 Stand 姿态；回执必须引用原目标和技能，资源数量仍为零。
5. 再推进 5 秒覆盖原效果截止点，背包数量仍与读条前一致，事件历史不能有该资源的 Hit/Miss/Killed。三类都通过后，保存报告和读条截图。

浏览器事件历史还拒绝取消前的普通攻击或技能攻击事件。`resources/showcase` 会替换地图的普通 NPC，不能用它安全构造一个已经锁定主角的活怪物；因此这项浏览器断言仅证明本场景没有先行反击事件。带真实攻击者的非空竞争由 `server/crates/server/src/session/assistant_resource_tests/tests.rs` 的三类服务端 AAA 和 `server/crates/server/src/assistant/source_resource_competition_tests.rs` 的三类 runtime AAA 覆盖。若这些断言缺失，不能声称浏览器单独证明了攻击者竞争。

## 运行与产物

先运行离线合同：

```sh
uv run --offline --with pytest pytest -q client/test/test_assistant_resource_lost_target_pwright.py
```

真实浏览器运行需要 `--url`、`--backend-url`、`--server-pid`、`--server-binary`、`--expected-server-sha256`、`--storage-namespace`、`--work-dir` 和 `--out`。`--url` 必须是 `http://dev.example.com:9391/xlqy-assistant-exchange-20261010a/`，带 `server-port=14827`、`debug-simulation=1` 和指向同一隔离后端的 `asset-base` 查询参数。后端 URL 必须是 `http://dev.example.com:14827`。每次使用全新的工作和报告目录，避免复用 `.pwright/state.json` 或覆盖旧证据。

`report.json` 保存 source/二进制指纹、逐类夹具图像门禁、读条、清除前后状态、1 秒取消回执、原截止点之后的背包和完整动作历史。只在报告 `status=passed`、`browser_e2e=true`、全部 `checks=true` 时宣称通过。离线 AAA 故意污染 ID、图像、时钟、回执、姿态、攻击先后与奖励字段，以排除假绿报告。
