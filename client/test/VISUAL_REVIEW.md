# Playwright 视觉验收

完整的测试理念、覆盖汇总、双 Mac 执行模型、166 技能结果和故障复盘见
[`../../docs/visual-e2e-harness.md`](../../docs/visual-e2e-harness.md)。本文件保留各脚本的
日常运行说明。

统一入口：

```bash
cd client/test
pnpm run visual-review
```

默认访问 `http://127.0.0.1:8894/`，产物写入
`artifacts/visual-review/latest/`。远程或其他端口使用：

```bash
XLQY_REVIEW_URL=http://host:port/ pnpm run visual-review
```

## 截图契约

- 固定视口 `1280×800`，便于跨版本直接比较。
- 必须等待 `xlqy_ready`、地图格、玩家精灵和场景精灵都已绘制。
- 每个场景截图前关闭所有已知窗口，避免上一个场景污染下一个场景。
- 文件名使用稳定序号：世界、角色、背包、技能、生活技能、交易。
- `00-overview.png` 是交付给用户的一页总览；其余 PNG 用于查看原始分辨率。
- `report.json` 保存地图、玩家、窗口和资源加载状态，避免仅凭像素判断成功。
- `index.html` 是本地可浏览的截图 Dashboard。

新增功能时，在 `visual-review.mjs` 的 `shots` 表中添加一项；如果需要打开窗口，填写
`window`，脚本会自动打开、验证状态并截图。

视觉验收脚本负责如实展示当前实现，包括空白或未实现状态；它不应通过 mock、注入
fixture 或修改运行时状态来伪造成功画面。

## 场景分片

`scenario-review` 支持确定性的成本均衡分片：

```bash
XLQY_SHARD_TOTAL=2 XLQY_SHARD_INDEX=0 pnpm run scenario-review
XLQY_SHARD_TOTAL=2 XLQY_SHARD_INDEX=1 pnpm run scenario-review
```

分片编号从 `0` 开始。分片器按逻辑推进次数、截图次数和最大 setup 重试次数估算成本，
保证所有场景恰好进入一个 shard，并保持稳定分配。并发运行时，每个 shard 必须连接
独立的 debug-simulation 服务实例（各自使用自己的 SQLite 存储文件）；服务端暂停/推进时钟是实例级状态，
两个 shard 共享同一服务会互相改变逻辑时间。

测试模式可在页面 URL 中传入 `ws-url` 和 `asset-base`，让同一个 WASM 构建连接不同的
隔离服务。该覆盖仅在 `debug-simulation=1` 时生效，普通客户端仍使用编译期 endpoint。

## 166 技能分片

全技能测试按每个技能的 `sampleMs / 20ms` 预计帧数做稳定的贪心均衡，而不是按编号
简单切半：

```bash
XLQY_SKILL_PILOT_MODE=all \
XLQY_SKILL_PILOT_SHARD_TOTAL=2 \
XLQY_SKILL_PILOT_SHARD_INDEX=0 \
pnpm exec node skill-behavior-pilot.mjs
```

`XLQY_SKILL_PILOT_ENCODE=0` 可让远端 shard 只生成帧和 typed trace；
`XLQY_SKILL_PILOT_KEEP_FRAMES=0` 会在成功编码后删除临时帧。最终动画统一搬到
Mac mini 1 后执行：

```bash
XLQY_SKILL_ENCODE_ROOT=/path/to/merged \
XLQY_FFMPEG_PATH=/opt/homebrew/bin/ffmpeg \
pnpm exec node encode-skill-behavior-shard.mjs
```

编码器逐技能生成 `animation.gif` 和首帧，随后删除该技能的连续 JPEG，避免低磁盘机器
同时保留全部帧与全部动图。最后使用 `merge-skill-behavior-report.mjs` 校验恰好存在
166 个不重复 trace，并生成合并报告。
