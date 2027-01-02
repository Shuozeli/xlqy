# 极简网页版（web-lite）

浏览器里直接玩的极简客户端：不带任何原图和声音，地面由程序画，人物、怪物、宠物、房子、树木是重新画的像素图（`src/pixel/pages/*.webp`，共 1418 个图块、约 3.4 MB，按地区分包，用到才下载）。
首屏约 0.8 MB，进杭州城再下约 1.1 MB；以后每到一个新地区下那里的图包和地图数据。账号和正式客户端通用。

- 协议、会话、世界、玩法都在共用的 Rust 库里（`client/crates/web-facade`，编成 WASM）；
  这里的 TypeScript 只负责画画面和把点击、按键交给它。不要在这里重写任何玩法规则。
- `src/pixel` 像素画面（`scripts/pixel/build_atlas.py` 从 `pixel-sheets/` 里的图纸切图、统一配色；`scripts/pixel/plan/*.json` 写明每格画什么、游戏里每个造型和物件用哪个图块；图纸本身不进仓库），`src/art` 图标和量出来的表，`src/world` 渲染，`src/ui` 界面，`src/app` 连接、注册、取文件。
- `docs/` 是它的前身（手机版）的设计稿，画法部分仍然适用，界面和部署部分以本文为准。

## 数据从哪来

| 文件 | 内容 | 来源 |
|---|---|---|
| `public/art/*.bin` | 平均颜色、宽高、16×16 轮廓、用途，没有像素图 | 从原图量出来的（`objects.bin` 由 `build_atlas.py` 写出） |
| `scripts/pixel/plan/sheets.json` | 画图用的文字说明 | 物件的说明是看着原图写的文字，画图时只给了文字 |
| `static/maps/*.fbs` | 地图布局 | 打包时由 `XLQY_MAP_FRAMES` 指定的目录复制 |
| `nav/*.fbs` | 小地图和寻路摘要 | WASM 构建时生成 |

这几类都由原游戏量出或转出，提交到公开仓库之前要先问所有者。

## 构建

```bash
export VITE_XLQY_WS_URL=wss://game.example.com/ws   # 正式构建必填
export XLQY_MAP_FRAMES=/path/to/map/frames
pnpm install && CARGO_INCREMENTAL=0 pnpm run build  # 输出 dist/
```

`VITE_XLQY_ALLOW_WS_OVERRIDE=1` 允许用 `?ws-url=` 换服务器，只给测试用；正式构建不要开，
否则别人能用一个链接把玩家的账号密码骗到自己的服务器。

页面地址必须在服务器的 `XLQY_WEB_ORIGINS` 里，否则连不上。所有资源都用相对路径，可以放在子目录。
`.wasm` 要由网站压缩传输（gzip 或 brotli），其余数据文件已经压好。

## 测试

`test/pixel/gallery.ts` 不连服务器就能画出任何地图的任何一处，改画面后用 `gallery_shots.mjs` 批量拍照检查。

```bash
pnpm test
XLQY_PHONE_URL=http://test.example.com:9601/ node test/review/run.mjs first-hour
XLQY_PHONE_URL=http://test.example.com:9601/ node test/e2e/desktop.mjs
```

只对测试服务器跑，会注册新账号。
