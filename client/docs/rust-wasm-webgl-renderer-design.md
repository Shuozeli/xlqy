# XLQY Rust WASM WebGL2 Renderer 设计草案（历史方案）

> This proposal is superseded by
> [`frontend-module-design.md`](frontend-module-design.md) and the
> [Bevy-native migration plan](../../docs/bevy-native-client-migration-plan.md).
> Historical alternative. The current decision is Bevy world rendering plus
> egui screen UI; see `../../docs/egui-screen-bevy-world-plan.md`.
> This document remains as design history and size-budget reference only; none
> of its target-state or migration instructions are active.

目标：不用 JS Canvas renderer，也不用 Bevy/egui/Lightyear 作为正式前端 runtime；改成一个小型 Rust WASM 自研 WebGL2 renderer。HTML 只提供 `<canvas>` 和 loading/error shell，JS 只做 bootstrap、fetch、事件转发。

## 背景判断

当前 Lightyear/Bevy spike 证明了 movement protocol 的一些思路，但不适合作为 XLQY 正式前端：

- dev served wasm 已经 106MiB，另一台 Windows Chrome 冷启动 30-75 秒。
- `target/` build cache 到 21GiB，开发体验差。
- 页面只画 movement grid，没有接地图、建筑、asset registry/IaaS。
- 依赖链包含 Bevy renderer、wgpu/naga、egui/inspector、Lightyear example tooling。即使 release/gzip 后能降一些，架构复杂度和启动成本仍偏高。

同时，回到 JS Canvas renderer 也不是目标：地图、遮挡、sprite、UI 每帧由 JS 做，会继续碰到性能和维护成本问题。

因此新方向是：

```
HTML canvas
   │
thin JS bootstrap only
   │
Rust WASM runtime
   ├── flatbuffers wire decode/apply
   ├── typed WorldSnapshot / ViewState
   ├── asset + texture cache
   ├── map/scene renderer
   ├── sprite/HUD/minimap renderer
   └── movement prediction/interpolation
        │
        ▼
WebGL2 draw calls, batched
```

## 非目标

- 不使用 Bevy/egui/wgpu/Lightyear 作为 browser runtime。
- 不在 JS 中实现 draw loop。
- 不在第一版实现完整 MMO UI 的所有窗口。
- 不重新发明服务端协议；沿用 `xlqy-wire`/FlatBuffers 方向。
- 不部署/发布；先做本地 spike 和体积验证。

## 目标约束

第一版可接受预算：

- initial wasm release + gzip/br：目标 1-5MiB，硬上限 10MiB。
- 首屏 loading 到第一帧：目标 <2s，硬上限 5s（冷缓存资产另算，但必须显示进度）。
- renderer crate 不依赖 Bevy/egui/wgpu。
- JS glue 只允许做：
  - load wasm
  - 找 canvas
  - `fetch`/WebSocket 原始 bytes
  - browser input events → Rust
  - requestAnimationFrame 调 Rust `tick`

## crate 划分

建议新增：

```
client/
  crates/
    core/             # 已有：纯 typed state/view/reduce，不依赖 wasm/render
    wire/             # 已有：fbs bytes -> WorldSnapshot/apply, C2s encode
    render-webgl/     # 新：纯 renderer + atlas + batching；依赖 web-sys/gl
  wasm-client/        # 新：wasm-bindgen entrypoint, browser IO, main loop
```

关系：

```
wire ──► core
render-webgl ──► core
wasm-client ──► core + wire + render-webgl
```

`render-webgl` 不应该依赖 `serde_json`、network、window/UI protocol。它只接受 typed render inputs。

## 数据流

### 登录/世界状态

继续复用当前迁移方向：

- server `/ws` 发 FlatBuffers binary。
- `xlqy-wire` 解码 `S2cWorldSnapshot` 或后续增量事件。
- `WorldSnapshot` 是前端唯一权威 typed state。
- renderer 每帧从 `WorldSnapshot + LocalPresentationState` 构建 draw list。

### 地图资源

现有 Rust client 已有关键入口：

- `fetch_map(name)`：请求 `/map/{name}`。
- map descriptor 包含：
  - `map`/`image`
  - `world_w/world_h`
  - `tile_cols/tile_rows`
  - `tiles.base + tiles.grid`
  - blocked/passability cells
- `scene_json_path(map_image)`：从 map image 推导同 ID 的 scene JSON。
- `attach_scene_objects()`：只保留 Canvas painter 所需的 `ground_objects` 和 `objects`，避免带入大重复 registry。

新 renderer 第一阶段可以仍然消费这个 descriptor/scene JSON，因为它是资源描述，不是实时 gameplay 协议。后续再把地图 descriptor 迁成 FBS 或二进制 manifest。

### 资产 URL

继续保持数据里只存 asset id/path，客户端根据 asset host 拼 URL：

- dynamic sprites/icons：`/asset/{id}`
- Canvas static map bundle：`/assets/...`
- source image path：`/png/source/image/foo.png` → `/assets/img/foo.png`

但 renderer 内部不能每帧请求 URL；必须通过 `AssetCache`：

```
AssetId/Url -> Loading | Ready(TextureHandle) | Failed
```

## Renderer 架构

### 核心类型

```rust
struct Renderer {
    gl: WebGl2RenderingContext,
    programs: Programs,
    textures: TextureCache,
    atlases: AtlasCache,
    batches: Vec<Batch>,
    viewport: Viewport,
}

struct FrameInput<'a> {
    world: &'a WorldSnapshot,
    presentation: &'a PresentationState,
    assets: &'a AssetCache,
    now_ms: f64,
}

struct DrawQuad {
    texture: TextureId,
    dst: Rect,
    uv: Rect,
    color: [f32; 4],
    layer: Layer,
}
```

### 第一版渲染路线

先使用 WebGL2 textured quads：

- 一个 shader：texture + vertex color。
- 所有地面 tile、建筑、sprite、UI bitmap 都走同一套 quad batch。
- 按 texture/layer 分 batch；后续做 texture atlas 降 draw calls。

不急着做：

- skeletal animation
- complex text shaping
- WebGPU
- 多 render target

## 地图绘制

沿用现有 Canvas/egui 逻辑，但搬到 WebGL batch：

1. 固定 800×600 logical plane，按窗口等比缩放，letterbox。
2. camera 以本地玩家世界坐标为中心。
3. 根据 viewport 反算 visible world rect。
4. 根据 `tile_cols/tile_rows/world_w/world_h` 算 visible cell range。
5. 每个 visible cell：
   - 优先画真实 terrain tile PNG：`{tile_base}/{tile_name}.png`
   - tile 未 ready 时 fallback 到 baked map image 对应 UV slice
6. blocked grid 只作为 debug overlay，不作为默认地面。

关键：不要整张大地图每帧画 full image。只画 visible cells。

## 建筑/遮挡顺序

必须保留原 Canvas 客户端的 source painter order。

现有 Rust client 已经实现并测试了：

- `scene_object_quad(object)`
- `source_quad_at(x, y)`
- `source_quad_compare(existing, incoming)`
- `source_painter_order(drawables)`

新 renderer 直接迁移这些纯函数到 `render-webgl` 或 `core::render_order`：

```
ground_objects
  ↓
source_painter_order(scene_objects + entities + portals + player)
  ↓
labels / HP bars / targeting overlays
  ↓
HUD / windows
```

这解决“建筑遮挡顺序”问题，不能退回简单 `y sort`。

## 小地图

沿用已确认的原版比例：

- 小地图 UI box：160×120。
- 不是把全局地图压缩到 box。
- 从 map/minimap image 取 player-centered 160×120 source crop。
- 对杭州城，1760×1200 minimap 对 28160×19200 world，比例 1:16。
- crop 以 player 映射点为中心，边界 clamp。

WebGL 实现：

- 一个 quad 画 minimap crop，使用 source crop 转 UV。
- 玩家/实体点可以先用 small colored quads/circles 近似。

## Movement 接入

不要把 Lightyear/Bevy runtime 带进来；只迁移协议思想：

- 客户端本地 presentation state 立即移动/插值。
- C2s 发送 source-style move/path command。
- server ack/authoritative update 只在：
  - 首次进入地图
  - 地图切换
  - 大偏差
  - server 拒绝路径
  时纠正本地位置。
- 不用每秒全量 snapshot 覆盖本地 movement presentation。

已有 Rust client 对 position override 的处理经验要保留：小幅 server update 不应把正在走路的人拉回旧位置。

## Text/UI 策略

第一版先分层：

1. world/map/sprite/minimap：WebGL2。
2. HUD bitmap 和核心窗口：WebGL2 textured quads。
3. 文本：
   - Spike 阶段可先用 browser overlay/Canvas2D hidden atlas 生成 bitmap glyphs。
   - 正式方向用 glyph atlas：Rust 侧维护 text layout + glyph texture。

不要第一版就完整复刻所有 rich text；先保证地图、建筑、玩家、移动、小地图。

## Loading/错误体验

HTML 保留 loading shell：

- wasm 下载/初始化前显示 loading。
- 资源加载显示 map/atlas progress。
- `panic`/`unhandledrejection` 写入 error panel。
- 首帧后隐藏。

这次 Lightyear spike 的白屏问题不能再出现。

## Spike 计划

### P0：最小体积验证

新增最小 `wasm-client + render-webgl`：

- 创建 canvas/WebGL2 context。
- 清屏 + 画一个 textured quad。
- 不接 network。
- 输出 wasm raw/gzip/br size。

通过条件：

- release gzip/br 明显小于 Bevy/egui 方案。
- 无 30s 级别冷启动。

### P1：真实地图首帧

- fetch `/map/{name}` descriptor。
- 加载 map image + tiles grid。
- 可视 cell 绘制。
- 显示 loading progress。

通过条件：

- 杭州城可看到真实地面，不是灰网格。
- 只加载 viewport 附近需要的 tile/image。

### P2：scene objects + 遮挡

- 加载 scene JSON 的 `ground_objects`/`objects`。
- 迁移 source quad compare/order。
- 画建筑/树/玩家 placeholder。

通过条件：

- 角色在建筑前/后遮挡和 Canvas 版一致。

### P3：player sprite + movement

- 复用 sprite frame metadata。
- 显示站立/跑步方向。
- click-to-move 本地 presentation。
- 接 fbs C2s/S2c movement ack。

通过条件：

- 走路不回弹。
- server correction 只在大偏差/地图切换触发。

### P4：minimap

- player-centered crop。
- player/entity dots。

通过条件：

- 比例和 Canvas/原版一致。

### P5：替换主 frontend world plane

- 当前 Bevy/egui client 只作为参考。
- 新 wasm-client 成为实验主入口。
- UI 窗口逐个迁移。

## 风险

| 风险 | 处理 |
|---|---|
| 资产格式仍是 JSON/散图，加载多 | first viewport-only loading；后续 atlas/manifest |
| 中文文本和 rich text | 先 bitmap/glyph atlas；复杂排版后置 |
| WebGL2 shader/texture 管理工作量 | 限制第一版只做 textured quad pipeline |
| 地图 descriptor 还不是 FBS | 可以暂时保留资源 JSON；实时 protocol 仍走 FBS |
| 遮挡排序难 | 直接迁移已验证的 source quad compare，不用 y-sort |
| 体积又变大 | 每阶段都记录 raw/gzip/br，设 CI budget |

## 推荐决策

接受：

- 正式 frontend 方向改为 Rust WASM + custom WebGL2 renderer。
- Bevy/Lightyear browser runtime 不进入 production frontend。
- JS Canvas renderer 不继续扩展。
- 先做 P0/P1 spike，用真实地图和体积数据决定是否继续。

下一步执行建议：先做 P0 最小 renderer crate，量 release/gzip/br，再做 P1 接一张真实地图。
