# XLQY mobile client: diagnosis and redesign

Status: approved by the owner on 2026-11-29 (option A, all defaults; see
§0). The app under study is the untracked Android client `android/`
(WebView shell + React UI + `web-facade` WASM, branch
`feat/android-mobile-v0814` at 1dda3681d, never merged). It was only read
and copied into measurements; it was not edited. The new client lives in
`mobile/` (milestone M0, branch `feat/mobile-m0`).

Owner report: 完全不work，很卡，技能释放不了，走路也走不了 (doesn't work at all,
very laggy, skills won't cast, can't walk).

## 0. Decisions (2026-11-29)

The owner answered §6.9 with "Yes, use defaults":

1. **Option A.** One mobile web client (`mobile/`: the `phone/` architecture
   plus a thin Android shell) on the shared Rust core. Option B (Bevy native
   for Android) is only the fallback at the M2 renderer go/no-go on the
   Pixel 10a.
2. **Art.** Original art in trimmed mobile atlases by default; the
   procedural art from `phone/` stays selectable per device. The renderer
   takes both through the same atlas interface.
3. **Stick plus cast.** A skill press while running is one press: the hero
   stops at the next point and then casts automatically. The rule lives in
   Rust (M1).
4. **Distribution (revised by the owner the same day).** One complete
   APK only (完整版): every resource — atlases, map packs, map frames, nav
   digests, audio, WASM, code — is bundled in the APK. The app never
   downloads a resource at runtime, because dynamic resource loading does
   not work reliably from mainland China. Its only network connection is
   the game server's binary WebSocket. There is no base APK and no
   streamed map pack; a resource or client change ships as a new APK
   (QQ group). Default atlas scale 0.84 (APK about 650 MB, §8.2); 0.6
   (about 430 MB) only if the device gate's GPU memory forces it.
   **Revised on 2026-12-07:** the app is not in a store, and the owner
   requires logic updates without a new APK (「我们不能上架，我们必须要支持逻辑
   更新，不能重新下apk，asset不会变」). The game logic (the Rust library and
   the scripts) now updates in place from a signed channel (§13). Assets
   still never download: they stay in the APK and do not change.
5. **Origin.** The app origin `https://appassets.androidplatform.net` may be
   added to the production `XLQY_WEB_ORIGINS` through the ops config (never
   through code), so the base64 native socket bridge is removed in M4.

The M0 results (atlas sizes, renderer spike) are recorded in §8.

---

## 1. Summary

The three symptoms have separate, reproducible causes. None of them is
protocol drift.

| Symptom | Main cause | Where | Evidence |
| --- | --- | --- | --- |
| 很卡 (lag) | Every world `drawImage` uses `imageSmoothingQuality = 'high'` at scale 0.84. The sources are huge original sprite sheets (median enemy sheet 3200×1920, up to 8000×4800) drawn into a 1830×824 canvas | `WorldCanvas.tsx:67-73`, `:399-407`, `:521`; `asset_url.ts:13,81-112` | Emulated phone in desktop Chrome, **no CPU throttling**: 19 fps (p50 50 ms). Forcing `'low'` and changing nothing else: 60 fps (p50 16.7 ms). The first cold run was 10 fps, with a 100 ms main-thread long task every frame. 224 `drawImage` calls and about 200 MP of source pixels per frame. |
| 走路也走不了 (can't walk) | (a) A cast while running desyncs the server, and the hero then freezes. (b) The joystick starts a brand-new trip every 420 ms (Stand, then server PathRequest, then Run). (c) The joystick aims at a fixed point 320×220 px ahead; when that point is blocked the path request fails and nothing moves. | `LandscapeHud.tsx:206-273`, `VirtualJoystick.tsx:11,45`, `mobile_actions.rs:118-127,161-178`, core `navigator/reply.rs` `travel()` | (a) A tap-walk of 1100 px with 攻击 tapped mid-walk froze after 280–410 px in "正在前往…", and the next walk was "被打断". (b) At 150 ms RTT: 107 px/s and moving 51% of the time, against 168–210 px/s for one tap. (c) Real touch on the joystick: 0 px moved in 6 s, notice "无法到达". |
| 技能释放不了 (skills won't cast) | The HUD sends `use_skill` with no source cast gate. Casts go out while running or mounted, for skills not on the quick bar, for skills still cooling down (the projected `cooldown` is always 0), and for skills that need 体力/怒气 (only `mana_cost` is checked). Every refusal reason goes to a chat line nobody sees. | `skill_rotation.ts:97-106,131,167`, `LandscapeHud.tsx:206-222`, `CharacterSkillsPanel.tsx:158`, facade `MobileAction::UseSkill` | Server replies captured: 请先把技能放到快捷栏, 重复使用该技能需要一定时间间隔, 法力、体力、生命或怒气不足，无法使用该技能, 当前状态无法执行此操作. A standing cast in range with a quick-bar skill does work: target HP 84→79→73. |

Secondary costs, measured but not dominant:
- Every server frame rebuilds the snapshot and re-renders the whole React app.
- `facade.view()` runs on every 50 ms tick (about 1.1 ms per call at 4× CPU throttle).
- Each WebSocket frame is base64-encoded and delivered through `evaluateJavascript` (about 2.5 ms per frame at 4× during combat).
- Every getter on the wasm-bindgen projection deep-clones its data (`getter_with_clone`).
- The hero position reaches the UI only on server frames, about 4 per second, in 64–72 px jumps.

**Recommendation (details in §5): option A.** Keep a thin Android shell, but
rebuild it as *one* mobile web client shared with `phone/`, in this order:

1. Move the desktop's correct movement and cast rules (`client/src/movement_sync`
   and `game_render/local_swing/quick_skill.rs`) into a shared crate that the
   facade uses.
2. Replace the Canvas2D original-sheet renderer with a WebGL2 sprite batcher
   over trimmed, mobile-scaled atlases.
3. Use a binary WebSocket path with no base64 and no `eval`.

Option B (Bevy native for Android) is the fallback if the M2 renderer spike
misses its frame budget on the Pixel 10a.

---

## 2. What was measured, and how

There was no password authentication anywhere and no production traffic.

- **Server:** the existing release binary `server/target/release/server`
  of the integration branch (0.8.22; nothing was rebuilt). It was bound to
  the development host's private tailnet address with `--debug-simulation`,
  on a throwaway Redis (`--save "" --appendonly no`).
- **Accounts:** two throwaway accounts with *resume tokens only*. The Redis
  keys `account`, `resume_token:<sha256>` and `resume_account` were written
  directly, and the client entered through the facade's
  `restore_login("xlqy-login-v1\n…")`. Each account's password field is a
  random value nobody knows.
- **Enemies:** `/debug/simulation/combat/showcase` placed 山鸡 in 杭州城.
- **Facade tier (Node 24):** the APK's exact WASM
  (`android/web/src/generated/facade`) over a real WebSocket. It replays the
  HUD's call patterns and classifies every C2S/S2C frame by its FlatBuffers
  union type. An optional added one-way latency (`LAT=75` gives 150 ms RTT)
  stands in for China→Tokyo.
- **Render tier (dedicated Chrome over CDP :9222):**
  - The APK's built `assets/web` bundle was served unmodified by `serve-lib`.
  - Every `/static/*` and `/nav/*` request was fulfilled from the APK's own
    `xlqy-assets.idx`/`.pack` shards through CDP `Fetch`, the same lookup as
    `XlqyAssetPack.intercept()`.
  - A JS shim reproduced `NativeWebSocketBridge` (base64 plus a string `eval`
    per frame).
  - The browser context was in-memory, with the cache disabled.
  - Emulation: 915×412 landscape, DPR 2.625 (the Pixel 10a's real metrics:
    1080×2424 px at 420 dpi), touch, Android UA, and CPU throttle ×1, ×4 or ×6.
- **Real device, read-only:** the test Pixel 10a is connected over adb. It
  runs **GrapheneOS** (Android 17) with the **Vanadium WebView 152**. The app
  was cached/frozen in the background; its last foreground RSS was 512 MB.
  Nothing was tapped or installed. The WebView devtools socket did not answer
  because the process was frozen.
- **Not done:**
  - The running `emulator-5554` belongs to another session. It did not answer
    adb within 120 s, and it was left alone.
  - No APK was built or installed. The disk fell to 0 bytes free during the
    session, so the emulator tier was skipped.
- **Cleanup:** the server, Redis, the `serve-lib` route, the Chrome lock, the
  CDP targets and the adb forward are all stopped or removed. The probe
  scripts (~100 KB) were kept outside the repository (§7).

### 2.1 Measurements

**Rendering.** Emulated Pixel 10a in desktop Chrome on an M-series Mac, so
the GPU is far stronger than the phone's:

| Condition | fps | p50 / p90 frame | Notes |
| --- | --- | --- | --- |
| As shipped (smoothing `'high'`), first cold run | 10 | 100 / 117 ms | 60 long tasks totalling 5.6 s in 6 s |
| As shipped, warm, three repeats | 19.0–19.1 | 50 / 67 ms | No long tasks, so the cost is GPU/raster |
| Same, `imageSmoothingQuality` forced `'low'` | **60.0** | 16.7 / 18.2 ms | Only change |
| Back to `'high'` | 19.0 | 50 / 67 ms | Reproducible toggle |
| `'high'`, sheets over 1 MP not drawn | 25 | 34 / 50 ms | The filter cost is spread over tiles, scenery and actors |
| `'low'`, CPU ×4 | 57–60 | 16.7 / 18.4 ms | Main thread is fine on M-series ×4 |
| `'low'`, CPU ×6 | 46–48 | 17 / 33 ms | 12–14% of frames over 33 ms |

Per frame: **224 `drawImage` calls**, about **193–215 MP** of source image
area. In 3.6 s, 2196 draws came from 1–8 MP sheets, 5304 from images under
1 MP, and 7480 from 128×64 tiles. The canvas backing store is 1830×824
(the DPR is capped at 2).

**Assets.** From the APK pack index:
- 30,120 entries totalling 856 MB in 5 shards. The debug APK is 864,855,790 bytes.
- Enemy stand sheets: median 3200×1920 (**24.6 MB RGBA decoded**); the largest,
  万年树妖, is 8000×4800 (**153.6 MB**). 49 of the 300 sampled are over 4096 px
  on a side, beyond many mobile GPUs' texture limit.
- Player layer sheets: median 640×832, up to 2440×1808 (17.6 MB).
- The image cache is **count-bounded** (1600 entries) and not byte-bounded.
  Run and attack sheets load on top of stand sheets.
- 16 `.json` entries (1.7 MB) are served to the page with MIME
  `application/json` and parsed with `res.json()` (`sprite_meta.ts:118-150`).
  That conflicts with the repo's no-JSON-serving rule.

**Walking.** Facade tier, as Android calls it:

| Pattern | RTT | Net / path in 4 s | Moving samples | C2S in 4 s |
| --- | --- | --- | --- | --- |
| One tap-to-walk | LAN | 819 / 838 px (210 px/s) | 76/77 | 1 PathRequest, 1 Run, 12 Move |
| Joystick hold (re-target every 420 ms) | LAN | 645 / 708 px (177 px/s) | 64/77 | 10 PathRequest, 10 Run, 9 **Stand**, 13 Move |
| One tap-to-walk | 150 ms | 653 / 670 px (168 px/s) | 62/78 | — |
| Joystick hold | 150 ms | 429 / 429 px (**107 px/s**) | **40/78** | 10 PathRequest, 8 Run, 8 Stand, plus 2× ResourceError **无法到达** |
| Joystick, real touch in Chrome (CPU ×1, ×4, ×6) | LAN | **0 px** in 6 s | — | Each re-target got "无法到达 (53,131)" |

The C2S timeline of a held joystick repeats every ~417 ms as
`Move, Stand, PathRequest, (RTT), Run`. During a tap-walk the driver
rebuilds the snapshot 4.3 times per second. The hero position the UI sees
jumps 64–72 px per snapshot, because the navigator's per-tick movement does
not bump the facade revision (`web-facade/src/client/receive.rs:92` bumps
only on frames).

**Cast while walking.** A second client observed the actor, as
`LandscapeHud` lets 攻击 fire mid-walk:
- Tap-walk 1100 px, then 攻击 at 600 ms: the hero walked 280–410 px and froze
  in phase Walking ("正在前往…"). Only 1 MoveResult came back for 5–6
  checkpoints.
- The next tap-walk moved about 200 px and then reported "前往 … 被打断".
- Joystick held plus 攻击 every second: frozen from 2.0 s to the end of the
  5 s window. Each new re-target failed with 无法到达.

This is the desync `ea6c38ca3` already fixed in the Bevy client: the server
stands the hero at its last checkpoint and drops later positions. The
Android/phone facade path never received that fix.

**Skills.** Server answers to the HUD's paths, captured from chat lines and
frames:

| HUD path | Result |
| --- | --- |
| F1 or F2 standing, in range, skill on quick bar | Works: target HP 84→79→73 |
| Cast mid-walk | Walk freezes (above). A repeat press gets 重复使用该技能需要一定时间间隔 (the projected `cooldown` is 0 for all 64 skills) |
| Skill learned but not on the quick bar (`buildAssistantSkillOrder` fallback 3, `resolveF1F2Slots` fallback) | **请先把技能放到快捷栏** |
| 攻击 rotation picking a skill that costs 体力/怒气 (only `mana_cost` is checked) | **法力、体力、生命或怒气不足，无法使用该技能** |
| 攻击 after a failed joystick move | **当前状态无法执行此操作** |
| Mounted: `set_mount(false)` and `use_skill` in the same tap | Not reproducible with a new character (no mount). Same unacknowledged ordering problem |

A new character gets a default quick bar (`server/default_quick_bar`), but
existing characters keep the original **empty** `m_QuickSkill` (no backfill).
The only way to bind a skill in the app is "装配", which always writes slot
index 1 (`CharacterSkillsPanel.tsx:158`). So an older character's 攻击 falls
through to non-quick-bar skills, and every cast is refused.

**Main thread and WASM boundary.** Chrome with CPU ×4, `'low'` smoothing (to
take the GPU out of the picture):
- `facade.view()` ran 132 times in 6 s idle, about 1.1 ms each (once per
  tick, from `syncRememberedAccount`, even when nothing changed).
- `scene_view()` costs 0.2–0.4 ms.
- `driver.run` costs 1.3–1.6 ms per call.
- React re-renders: 6 per 6 s idle, 35 while joysticking, 13 while tapping.
- The bridge shim spent 221 ms of `eval` on 87 frames (49 k base64 chars)
  during combat at ×4.
- About 20 `S2cStateUpdate` frames per second follow a cast. Each one is a full
  snapshot rebuild plus an app re-render.
- In Node on an M-series Mac, one snapshot plus one frame's facade reads
  sustain only 1444 iterations in 3 s (about 2.1 ms each, mostly GC and
  finalizer pressure from the getter clones). The JS heap grew 6.7 MB.

**Protocol.** No drift that matters.
- `LOGIN_VERSION` is 1 on both sides.
- `schema/` is unchanged from 1dda3681d to 0.8.22.
- The Android worktree's local, uncommitted additions (`immunity_seconds`
  appended to `S2cStateUpdate`, plus 70 modified client/server files) are
  backward-compatible FlatBuffers appends.
- The facade decoded every frame from the 0.8.22 server.
- Caveat: the APK's WASM was built from that dirty tree, not from 0.8.14.

---

## 3. Root causes in detail

### 3.1 Lag

1. **High-quality resampling of huge sources on every draw**
   (`applySpriteSmoothing`, `WorldCanvas.tsx:67-73`). At the fixed scale
   `0.84 × zoom` (`:521`), smoothing is on with quality `'high'` for every
   tile, scene object and sprite layer. That is the single biggest cost,
   measured at 19 fps against 60 fps on a desktop GPU. On a phone GPU, and
   with the frozen-texture eviction a 512 MB process suffers, it is worse.
2. **Whole sheets as textures.** A frame of a 320×240-cell 8-direction sheet
   forces the full 3200×1920 sheet, or larger, into a GPU texture.
   - A field with five monster kinds holds over 120 MB of decoded stand
     sheets, before run and attack sheets.
   - Sheets wider than the GPU's maximum texture size go to slow paths.
   - `drawImage` on a not-yet-decoded `HTMLImageElement` decodes synchronously
     on the main thread. `decoding = 'async'` does not apply to canvas, which
     explains the 100 ms long tasks on the cold run.
   - The LRU (`asset_url.ts:13`) counts entries, not bytes.
3. **Too many draws.** About 90–120 ground tiles are drawn one by one as
   128×64 images, scaled by +1 px to hide seams. Ground objects and scene
   objects come on top, then 2–4 layers per actor. That makes 224 draws per
   frame with no batching.
4. **Facade access in the hot path.**
   - Every projection struct is `#[wasm_bindgen(getter_with_clone)]`
     (51 structs), so each property read clones in Rust and allocates a new
     wrapper, which is freed later by a `FinalizationRegistry`.
   - The render loop maps about 30 getters per entity per frame
     (`WorldCanvas.tsx:423-474`). `snap.view.sheet?.profession` clones the
     whole sheet, bag included.
   - `buildSnapshot()` plus `syncRememberedAccount()` call `view()` twice per
     tick or message (`driver.ts:1107-1148`).
5. **Re-render granularity.** `useSyncExternalStore` at the `App` root
   (`App.tsx:39`) re-renders the HUD, dialogue, modals and the open panel on
   every revision, about 20 times per second after a cast.
6. **The bridge** (`NativeWebSocketBridge.kt:72-80,297-300`):
   - Each frame is base64-encoded and wrapped in a JS source string.
   - The string is posted to the UI thread, then sent by `evaluateJavascript`
     (IPC to the renderer, which parses and compiles the string), then
     decoded with `atob`, then given to WASM. There is no batching.
   - Sends go `btoa` → `@JavascriptInterface` (a synchronous binder call).
7. **Possible device factor, not verified:** GrapheneOS has a per-app
   **WebView JIT** restriction. With JIT off, V8 runs JS in Ignition only and
   WASM through the DrumBrake interpreter, which is several times to an order
   of magnitude slower. Check *Settings › Apps › 仙侣奇缘 › Exploit protection*
   (WebView JIT) on the Pixel. It does not explain the GPU-bound 19 fps, but
   it would multiply every main-thread number above.

### 3.2 Walking

1. **The joystick is a fresh trip every 420 ms.**
   - `VirtualJoystick` emits at most every 420 ms, through a 120 ms
     `setInterval`.
   - `handleJoystick` calls `walkTo(player + (dx·320, dy·220))`, then
     `walk_to_pos`, then `MobileAction::WalkTo`, then `travel()`.
   - `Navigator::travel()` always runs `finish_run` (Move + **Stand**), then
     `clear_route`, then `request_path` (server `C2sPathRequest`). Only after
     the RTT does it send `Run`.
   - The Bevy walker implements source `DoRun` re-targeting instead.
     `client/src/movement_sync/path_request.rs:31-56`: "a retarget never
     passes through DoStand / a stand frame"; it sends a new `Run` and keeps
     the path. It also finds paths locally on the static grid
     (`movement_sync/local_route.rs`), so the first step happens in the same
     frame.
   - The facade navigator has neither (the phone design doc lists this as
     M5, still open).
2. **Fixed-distance aim into walls.** A point 320 px ahead that falls in a
   blocked cell yields `NoPath`, and the hero does not move at all. The PC
   touch pad aims 192 px ahead through `request_walk_path` (source `DoRun`).
   The source clamps to the reachable end; a stick needs a
   walkable-point-along-ray search.
3. **Cast while running** (§2.1): freeze at the confirmation leash, then
   `被打断` on the next walk.
4. **Other blockers inside `walk_to`.**
   - `navigation.rs` refuses every walk while 挂机 runs (挂机中，请先停止挂机再前往).
     The HUD shows this only as a toast.
   - `walk_to` also resets the open panel on every joystick emission.
5. **Choppy hero.** The navigator moves every tick, but the revision bumps
   only on server frames, so the canvas sees about 4 position updates per
   second and smooths them with an 18/s exponential follow. The result is
   lag and visible speed pulsing.

### 3.3 Skills

The HUD goes straight to `ClientCommand::UseSkill` (`mobile_actions.rs:161-178`).
None of the source `KmGame::UseQuickSkill` / `KmSpc::UseSkill` rules run on
this path:
- standing only; a press while running only shortens the path;
- not while casting;
- not while cooling down;
- face the aim point;
- target resolution through `source_quick_skill_aim`.

In the desktop client those rules live in **Bevy-only** code
(`client/src/game_render/local_swing/quick_skill.rs`), so the facade cannot
reuse them. On top of that:
- the projection has no live cooldown and no non-mana costs;
- `skill_rotation.ts` falls back to skills that are not on the quick bar;
- 攻击 targets the nearest enemy at any distance and does not approach it;
- the dismount and the cast are sent in the same tick;
- refusals land in `play.chat`, and the HUD shows only `play.notices`.

### 3.4 Other findings worth fixing in any option

- `DEFAULT_WS_URL` (the production game socket) and `APP_HOST` (the
  production web host) are hard-coded: the WebView pretends to be the
  production web origin. That conflicts with the open-source ops-config rule
  (production domains belong in `~/.config/xlqy-ops/`).
- The bridge comment and the asset-loader comment contradict each other
  about which Origin the server accepts.
- There is no 记住登录状态 or resume-token storage (`take_login_store` is never
  drained).
- There is no foreground/background lifecycle handling. Android freezes the
  cached process, so the socket dies silently.
- The test suites are not gates. `testkit/e2e436` reports 436/436 PASS, yet
  E2E-057 "摇杆持续拖动移动" passes with netDist = 36 px and asserts only the
  absence of 无法到达. Most cases drive `f.walk_to_pos(...)` directly rather
  than touches, and the snapshot suite runs the TypeScript preview sandbox,
  which simulates combat, AFK, potions and shops in TS (`driver.ts:441-1099`),
  not the real rules.

---

## 4. How the three clients compare

| | Android app (this) | `phone/` (web, Preact + Canvas2D, procedural) | Desktop / Bevy |
| --- | --- | --- | --- |
| Game rules | Facade (good). A 650-line TS preview sandbox re-implements combat, AFK and items for demos (bad) | Facade. Small TS heuristics (`world/pursuit.ts` re-attack loop) | Shared crates plus Bevy-only movement and cast rules |
| Movement | Navigator `travel()` per 420 ms; Stand plus server path each time | Same facade path, re-aim every 240 ms, so the same stop-start | Correct: local FindPath, source `DoRun` retarget without Stand, cast gate |
| Casting | No gate, no cooldown, falls back to non-quick-bar skills | Direct `use_skill` too (`ui/world/World.tsx:71`), same gaps | Correct (`local_swing/quick_skill.rs`, ea6c38ca3) |
| Rendering | Canvas2D, original full sheets, `'high'` smoothing, 224 draws | Canvas2D, cached procedural tiles and actors, byte-budgeted LRU | wgpu, GPU atlases, native |
| Size | 865 MB APK (all 30,120 originals, uncompressed) | About 600 KB brotli first play (dist 31 MB including map frames) | Native client plus package. Bevy web WASM is 52.8 MB / 11 MB brotli |
| UI | React, landscape, many panels (good coverage) | Preact, portrait-first, panels M1–M4 | PC source UI (800×600) |
| Network | Native socket, base64 plus `eval` per frame | Browser WebSocket, binary | Native |
| Tests | Many cases, weak assertions, preview-based | Real-server review runs and snapshot sheets | Cast and movement harnesses (cast_motion_tests) |

In short:
- `phone/` got the architecture right: logic in the facade, a small download,
  a binary socket, a byte-budgeted cache.
- The Android app got coverage right: panels, landscape HUD, original art
  that the owner may want.
- Both inherit the same facade movement and cast gaps.
- The desktop already has the right movement and cast semantics, but they sit
  in Bevy code that neither web client can use.

---

## 5. Redesign options

### Option A: one mobile web client (`phone/` + Android shell) on the shared Rust core *(recommended)*

```
 FlatBuffers WS ──► web-facade WASM ──► xlqy-movement (new shared crate: walker,
                    (xlqy-app/core/wire)   local FindPath, DoRun retarget, cast gate)
        ▲                │  render_frame(): packed Float32Array per frame
        │                │  section revisions: scene / sheet / play / panels
 binary socket           ▼
 (no base64)     TS: WebGL2 sprite batcher  +  Preact UI (HUD, panels)
 Android shell: WebViewAssetLoader, lifecycle/resume, back, safe area, asset packs
```

- **Pros:**
  - One client for browser and APK; the PWA and the APK share all code.
  - Rules stay in Rust and are *moved out of* Bevy, which fixes `phone/`,
    Android and any future client at once.
  - Fast iteration (Vite).
  - A small base install.
  - Reuses the facade, the Android panels and the `phone/` work.
- **Cons:**
  - WebView GPU performance is less predictable than native.
  - The WebGL2 renderer and the atlas pipeline are new code.
  - Some WebView-specific behaviour: frozen background, input latency.
- **Risk gate:** the M2 renderer spike must reach the frame budget on the
  Pixel 10a (and on a low-end reference device) before the UI is rebuilt.

### Option B: Bevy native for Android (desktop client + mobile layer)

The desktop Bevy client is built for `aarch64-linux-android` (cargo-apk or
xbuild, wgpu on Vulkan or GLES). It reuses `game_render`, `movement_sync`,
`local_swing`, the touch pad and the `world_view` / `mobile_hud` work from
the earlier mobile layer.

- **Pros:**
  - Movement, casting and rendering are already correct and GPU-batched.
  - No WebView, no JS boundary.
  - The same code as the desktop release.
- **Cons:**
  - The UI is the PC source UI, and the owner rejected the PC login/HUD on
    phones. A mobile-native UI in `bevy_ui` costs more than DOM/CSS.
  - Android IME for Chinese chat and names is weak in Bevy/winit.
  - Lifecycle issues: surface loss, suspend.
  - Large native `.so`; new toolchain (NDK and the Rust Android target are
    not installed, about 2 GB).
  - The mobile web/PWA remains a separate client.
- **When to choose it:** if WebGL2 in the WebView cannot hold 50 fps on the
  target phones after M2, or if the owner wants exact PC visuals on phones.

### Option C: TWA/PWA of the existing Bevy web client

- **Pros:** almost no new code.
- **Cons:**
  - The 52.8 MB WASM (11 MB brotli) is exactly what the owner already
    rejected for phones.
  - Single-threaded Bevy WASM on mobile WebGL2.
  - The PC UI.
- Not recommended.

*(Kotlin UI plus Rust over JNI was considered and dropped. It moves the UI
and renderer into a third stack with no reuse, and raises the risk that
rules leak into Kotlin.)*

### Recommendation

**Option A**, built in the order of §6, with **Option B as the fallback at the
M2 gate**. The first milestone (shared movement and casting in Rust) is
needed by every option, and it fixes walking and skills even before any new
renderer exists.

---

## 6. Option A in detail

### 6.1 Architecture and code ownership

- **New shared crate `client/crates/movement`**, or a module in `xlqy-core`,
  ported from `client/src/movement_sync` and
  `client/src/game_render/local_swing/quick_skill.rs`:
  - walker state, local route (`source_path` FindPath on the map's static
    grid from the nav digest or map frame);
  - `DoRun` retarget without Stand;
  - checkpoint cadence and the confirmation leash;
  - `MoveResult` handling;
  - the quick-skill press decision (Cast, StopRun or Ignored), the cast
    cooldown and in-flight state;
  - mount handling (dismount, then wait for the ack, then cast).

  Bevy and the facade both depend on it; Bevy keeps only the ECS glue. That
  is the M5 the phone design already called for.
- **Facade API v2.** All of it is Rust; TS only forwards input.
  - `stick(dx, dy, now)` / `stick_release()`: aim along the direction,
    clamped to the farthest walkable point on that ray (from the obstacle
    grid), retargeting the live Run.
  - `tap_world(x, y)`, `tap_entity(id)`: approach-and-act per source
    `DoWithObject` (talk, pick up, attack lock).
  - `press_skill(slot)`: the source `UseQuickSkill`.
    - Target is the locked target, else the nearest hostile inside
      400×300, else the hero.
    - The skill must be on the quick bar; the press is refused locally
      otherwise.
    - While running, the press stops at the next point, then casts. Whether
      the second step is automatic is an owner decision; the rule is coded
      in Rust.
    - Cooldown, cost (mana/体力/怒气) and mounted checks come with typed
      refusal reasons.
  - `press_attack()`: the HUD's single big button. It runs the 挂机助手
    `attack_slots` order, but inside Rust, against the server's quick bar.
  - `quick_bar_assign(skill, slot)` with a free-slot helper.
  - `render_frame(now) -> Float32Array`: hero and entities as id-hash, x, y,
    dir, action, frame, sprite-key and hp-ratio, plus FX. One call per frame,
    with no getters.
  - Section revisions (scene, sheet, play, per panel), so the UI re-renders
    only what changed; the snapshot is built from plain data with no
    `getter_with_clone` in hot paths.
  - Feedback: every server refusal line becomes a typed `notice` with a kind
    (rejected cast, path, state), and the HUD shows it as a toast.
- **Delete** the TS preview sandbox. Offline demos use a recorded FlatBuffers
  session replayed through the real facade, which the facade tests already
  build frames for.

### 6.2 Rendering pipeline

**Engine.** WebGL2 (`OffscreenCanvas` in a worker where available),
instanced quads, one draw call per atlas page per layer. Canvas2D stays only
as a fallback, with `imageSmoothingQuality` at `'low'` and per-frame atlas
crops, never whole sheets.

**Ground.**
- Prebake 1024×512 ground chunks per map: offline in the asset tool, or once
  at map load into GPU textures from the 128×64 tiles.
- Use about 6–12 quads per frame instead of about 120 draws. Animated tiles
  stay as their own small atlas.

**Actors and scenery.**
- An offline tool, `tools/mobile_atlas`, trims every frame of every action
  sheet to its opaque box. It keeps the anchor and per-frame offsets from the
  existing meta (player, mount, NPC, enemy, skill FX).
- It downscales the frames to the mobile render scale (0.84 at DPR ≤ 2, so
  about 1.0–1.25× of the on-screen size) and packs them into 2048×2048 atlas
  pages.
- Page format: WebP, plus KTX2 (ETC2/ASTC) once measured.
- Metadata is a FlatBuffers art table (as `phone/` does with `.bin`), not
  JSON.

**Budgets.**
- Byte-budgeted texture cache, starting at about 192 MB on a 4–8 GB phone.
- Decode through `createImageBitmap` in a worker; never draw a source that is
  not decoded yet.
- Prefetch the atlas pages of entities inside the server's ±512×±384
  coverage.

**Resolution.** Cap DPR at 2. Add a dynamic resolution scale from 1.0 down
to 0.75 when p90 exceeds 20 ms.

**Y-sort.** The existing single queue (scene objects and entities by sort-Y)
moves to a typed-array sort on the frame data.

**Art source, an owner decision.**
- (i) Original art via the mobile atlases (default; faithful).
- (ii) The procedural art from `phone/` (tiny, already chosen for the
  browser).

The renderer takes both through the same atlas interface.

### 6.3 Input model (landscape)

**Movement.**
- A floating joystick appears where the left thumb lands in the left 40% of
  the screen.
- The stick goes through `stick()` (Rust); continuous, no Stand between aims.
- Tap on the ground walks there.
- Tap on an NPC or a drop approaches and acts.
- Tap on an enemy locks the target (ring) and starts attacking.
- Long-press on an enemy opens its info.

**Combat cluster (bottom right).**
- One large 攻击 button calls `press_attack()`.
- F1–F4 sit in an arc; a page toggle shows F5–F8. A slide-up opens F9 and
  F10.
- Each slot shows a cooldown ring and a cost-shortfall tint from the
  projected skill state.

**Targeting.**
- The locked target is shown in the top-center target pill. Tap the pill or
  the empty ground to clear it.
- Auto-target is `source_quick_skill_aim` in Rust.

**Quick bar sync.**
- The slots *are* the server's `m_QuickSkill` F1–F10.
- The skill panel's "装配" asks which slot (a drag or a slot picker), calling
  `assign_quick_skill(skill, slot)`.
- An existing character whose quick bar is empty gets a one-time prompt to
  fill it from the default declaration's order, as a server command.

**Quick items.** Five slots (`use_quick_item`) above the combat cluster, plus
travel items.

### 6.4 HUD and UI layout (915×411 CSS px on the Pixel 10a)

```
┌───────────────────────────────────────────────────────────────────────┐
│ [头像 Lv HP/MP/EXP]  [buffs]      [target pill]          [minimap][≡] │
│ [task chip]                       [toast: refusal / notice]           │
│                                                                       │
│                          world (full screen)                          │
│                                                                       │
│  (floating stick)                              [qi1..qi5]  F3  F4     │
│  [挂机][坐骑][打坐]        [chat strip 1 line]         F2  ( 攻击 )   │
└───────────────────────────────────────────────────────────────────────┘
```

- Safe-area insets come from the shell. Every hit target is at least 44 px.
  The HUD covers at most about 18% of the world area.
- Panels (bag, character and skills, tasks, shop, warehouse, map, social,
  AFK, settings) are side sheets, reusing the Android app's panels ported to
  the `phone/` Preact component set. Back closes the top sheet.
- Updates are selector-based: HUD numbers re-render at most 10 times per
  second from section revisions, panels only when their section changes,
  and the world never re-renders through Preact.

### 6.5 Assets: size and loading

> **Superseded (2026-11-29, decision 4 revised):** there is no base APK and
> nothing is streamed. Every pack below is bundled in the one complete APK;
> the proposal is kept only as the record of what was considered.

Today the debug APK is 865 MB, holding all 30,120 originals uncompressed,
including 40 MB of audio and the 201 MB of enemy sheets.

**Proposal: a base APK of at most 40 MB.** It holds:
- the shell, the web bundle, the WASM (1.9 MB raw);
- the art table;
- the atlases for login, 杭州城 and the starter fields;
- the UI.

**Map packs.** Per-region atlas packs (`.pack` with a FlatBuffers index, as
now), either:
- bundled in the APK for the offline/QQ-group build, the "完整版" with an
  estimated 150–250 MB of mobile atlases; or
- streamed on first entry from the static download host (binary only; no
  JSON on any serving path).

**Integrity.** Each pack is verified by its digest (the XLPK index gains a
SHA-256 per pack). Packs live in app storage.

**First-load target:** under 3 s to interactive on the Pixel 10a with the
base APK. Every first map-pack fetch shows its progress.

The atlas tool's output size is the M2 measurement, so the 150–250 MB
estimate must be confirmed there.

### 6.6 Networking

- **No base64 or `eval` bridge.** Prefer the WebView's own `WebSocket` with
  `binaryType = 'arraybuffer'` from a `WebViewAssetLoader` origin
  (`https://appassets.androidplatform.net`). That origin is added to the
  server's `XLQY_WEB_ORIGINS` through the ops config, not through code and
  not by spoofing the production web host.
- If a native socket is still needed (proxies, TLS pinning), deliver frames
  through `WebViewCompat.postWebMessage` / `WebMessagePortCompat` with
  `ArrayBuffer` payloads (androidx.webkit `WEB_MESSAGE_ARRAY_BUFFER`),
  batched once per animation frame.
- **Reconnect and lifecycle.**
  - Implement 记住登录状态 through `take_login_store` and the resume token
    (`restore_login`); the facade and server already support it.
  - On `onStop`, keep the socket for N seconds, then close it cleanly.
  - On `onStart`, resume: `C2sResume`, then a fresh world snapshot, then the
    navigator re-placed.
  - Show the facade's reconnect state in the HUD.
- **Server URL** comes from build configuration or ops config, never a
  hard-coded production URL in the repo.

### 6.7 Testing: E2E-first, the same gate as the desktop release

1. **Facade tier (Node, CI, minutes).** These are the probes of this
   diagnosis turned into tests:
   - Real server on its own throwaway SQLite file, token-seeded accounts.
   - Assertions:
     - Joystick hold for 4 s at 150 ms RTT keeps at least 90% of samples
       moving and sends no `C2sStand` between aims.
     - Cast while running sends no `UseSkill` until the hero stands, and the
       server and client positions stay within one cell (observer client).
     - Non-quick-bar, cooling and short-on-cost presses are refused locally
       with a typed reason.
     - Blocked-direction stick moves to the reachable point.
2. **Browser tier (dedicated Chrome, emulated phone).**
   - The real bundle, with assets fulfilled from the packs.
   - Touch input only.
   - Frame gate at CPU ×4: p90 ≤ 20 ms and fewer than 2% of frames over
     33 ms, idle, joystick and combat.
   - Long tasks under 50 ms.
   - Texture cache within budget.
3. **Emulator tier (AVD arm64, headless, `-no-snapshot-save`).**
   - Install the APK and drive the same scenarios with
     `adb shell input` / WebView CDP touches.
   - `dumpsys gfxinfo` / `meminfo` gates.
   - Assertions against server truth from an observer client, not against
     the client's own state.
4. **Device pass (Pixel 10a, GrapheneOS, WebView JIT on and off) and the slow
   link** before release. These join the existing browser, Windows and
   slow-link E2E gate.

A pass requires movement and HP changes confirmed by the server. "No error
notice" is not a pass.

### 6.8 Milestones

| # | Content | Done when |
| --- | --- | --- |
| **M0** (spike, 2–3 days) | Measure on the Pixel 10a with throwaway changes in a copy: `'low'` smoothing, DPR 2, no per-frame `view()`. Check the GrapheneOS WebView JIT setting. Atlas-tool prototype on 3 enemies and 1 player variant: real sizes. | Device fps and memory numbers; the atlas size estimate replaces the 150–250 MB guess |
| **M1** | Shared movement and cast crate (ported from Bevy, Bevy switched to it); facade `stick` / `tap_*` / `press_skill` / `press_attack` / quick-bar assign; typed refusals; live skill cooldown and costs in the projection | Facade-tier gate green; desktop cast and motion tests still green |
| **M2** | WebGL2 batcher, ground chunks, atlas tool plus FlatBuffers art table, byte-budgeted cache, `render_frame()` | Browser-tier frame gate; **go/no-go for option A against B on the Pixel 10a** |
| **M3** | Landscape HUD and UI on Preact (ported panels, quick-bar editor, toasts); section revisions | Every HUD control maps to a facade action; panels reviewed on device |
| **M4** | Android shell v2: `WebViewAssetLoader`, binary socket, lifecycle and resume, back, safe area, every pack bundled, client-version gate | One complete APK; zero runtime resource downloads (build fails on an off-origin asset URL); an outdated APK is told to install the new one, never downloads it; reconnect survives a background freeze |
| **M5** | Emulator and device E2E gates in the release checklist; first release | All four test tiers green, plus the slow-link pass |

### 6.9 Decisions for the owner

1. Option A, with B as the fallback at the M2 gate?
2. Phone art: original art in mobile atlases by default, or procedural as in
   `phone/`, or both, selectable per device?
3. Stick plus cast: should a skill press while running auto-cast after the
   stop (one press), or follow the source exactly (the first press stops,
   the second casts)?
4. Distribution: a complete offline APK (about 150–250 MB, estimated) for the
   QQ group, a base APK with streamed map packs, or both?
5. May the app origin (`https://appassets.androidplatform.net`) be added to
   the production `XLQY_WEB_ORIGINS` through the ops config, so the native
   socket bridge can be removed?

---

## 7. Evidence index

**Android app** (the untracked `android/` of `feat/android-mobile-v0814`):
- `web/src/world/WorldCanvas.tsx`:
  - 67-73: `'high'` smoothing;
  - 399-407: DPR, `getBoundingClientRect` per frame;
  - 423-474: per-frame getters;
  - 521: scale 0.84;
  - 997-1039: tap handling.
- `web/src/core/asset_url.ts`: 13 (count-bounded LRU of 1600), 81-112 (lazy
  `Image`, drawn before decode).
- `web/src/core/driver.ts`:
  - 20: hard-coded production WS;
  - 441-1099: TS preview sandbox;
  - 1107-1148: `run`, `buildSnapshot`, `view()` per tick.
- `web/src/App.tsx`: 39 (root `useSyncExternalStore`), 62-65 (20 Hz tick).
- `web/src/hud/VirtualJoystick.tsx`: 11, 23-49 (420 ms emit).
- `web/src/hud/LandscapeHud.tsx`: 206-222 (dismount and cast in one tick),
  224-254 (nearest enemy at any range), 256-260 (fixed 320×220 aim),
  262-273.
- `web/src/core/skill_rotation.ts`: 97-106 (non-quick-bar fallback), 131
  (mana-only check), 167-168.
- `web/src/panels/CharacterSkillsPanel.tsx:158`: "装配" always slot 1.
- `app/src/main/java/com/xlqy/mobile/NativeWebSocketBridge.kt`: 72-80, 297-300
  (per-frame base64 and `evaluateJavascript`).
- `XlqyAssetPack.kt:169,186`: production host, JSON MIME.
- `app/build.gradle.kts`: `noCompress` on every asset type.
- `testkit/e2e436/suite_01_04.mjs:741-753`: weak joystick assertion.

**Facade and core** (same worktree):
- `client/crates/web-facade/src/game/mobile_actions.rs`: 118-127 (WalkTo
  goes through `travel`), 161-178 (raw UseSkill).
- `client/crates/web-facade/src/game/navigation.rs`: `walk_to` (refused
  during 挂机, panel reset).
- `client/crates/core/src/navigation/navigator/reply.rs`: `travel()` (Stand
  and server path every time).
- `client/crates/web-facade/src/projection/scene.rs`: 493-498 (navigator
  position), 711 (cooldown is a static field).
- `client/crates/web-facade/src/client/receive.rs:92`: revision bumps only on
  frames.
- `getter_with_clone` on 51 projection structs.

**Desktop references:**
- `client/src/movement_sync/path_request.rs:10-56` (retarget without Stand)
  and `local_route.rs` (local FindPath).
- `client/src/game_render/local_swing/quick_skill.rs` (cast gate; commit
  ea6c38ca3).
- `client/crates/core/src/skill_targeting/quick.rs` (shared aim).
- Server quick-bar rule: 25a3e1911 / 541c885b4.

**Probe scripts** (kept outside the repository, in the diagnosis session's
scratch directory `android-diag/`):
- `harness.mjs`, `probe1..6.mjs`: facade tier.
- `cdp.mjs`, `run_live*.mjs`, `run_render*.mjs`: browser tier.
- `pack.mjs`, `packstats.mjs`: asset pack analysis.

They needed a server, a Redis and seeded tokens, which were all removed.

---

## 8. M0 results (2026-11-29)

Branch `feat/mobile-m0`, based on `integration/parity-1122` at e57a95605
(0.8.23). Everything below was measured; nothing is extrapolated unless it
says so.

### 8.1 The `mobile/` project

```
mobile/
├── index.html, spike.html        app shell; M0 renderer spike page
├── package.json, vite.config.ts  pnpm, Vite 8, TypeScript 6, Preact 10, flatbuffers
├── scripts/                      build-wasm (facade -> src/generated, gitignored),
│                                 gen-art-schema (flatc-rs TS readers), dev (Tailscale bind),
│                                 csp, no-json-gate, copy-maps, copy-map-frames, budgets
├── src/
│   ├── app/                      facade driver, config (server URL = build config), storage   <- phone/
│   ├── art/                      procedural-art plumbing and painters                         <- phone/
│   ├── ui/                       Preact component set (pregame screens, sheets, toasts)       <- phone/
│   ├── world/                    camera, Y-queue, quests, procedural painter glue             <- phone/
│   ├── panels/                   landscape panels ported to Preact, live facade only          <- v0814 android/web
│   └── render/                   NEW: WebGL2 batcher, page cache, ground chunks, art table,
│                                 facade frame source; art_fbs/ = generated readers
├── spike/                        renderer spike entry (measurement hooks on window.__m0)
├── test/                         vitest: procedural art (phone/), art table round trip,
│   └── perf/frame-gate.mjs       browser-tier frame gate (CDP, emulated Pixel 10a)
└── android/                      Kotlin shell for M4                                          <- v0814 android/
schema/mobile/art.fbs             append-only FlatBuffers art table
tools/mobile_atlas/               atlas tool (uv; Pillow, NumPy, flatbuffers) + pytest
tools/procedural_art/             phone art-table builder (copied; `pnpm run art`)
```

What was deliberately not copied: the TS game-rule sandbox
(`driver.ts:441-1099`), every `.json` asset and loader (`sprite_meta.ts`,
`asset_url.ts`), the hard-coded production socket and web host, the base64
`NativeWebSocketBridge`, `LandscapeHud`/`VirtualJoystick` (input is M1),
and `AfkPanel` (sandbox-driven; the facade AFK settings sheet from `phone/`
is kept). The Android shell now serves from
`https://appassets.androidplatform.net` (decision 5) and 404s JSON.

**Facade dependency (blocker for M1).** The committed `web-facade` on the
integration branch has no scene projection: `scene_view`, `map_scene`,
`map_grid`, `on_map_resource`, `walk_to_pos`, `attack_entity`, `use_skill`,
`assign_quick_skill` and the `Scene*View` classes exist only as uncommitted
work behind `phone/`. `mobile/` typechecks and runs against that projection;
M0 built it from a scratch copy of the integration tree with that work
applied (`XLQY_FACADE_CLIENT=<client dir> pnpm run wasm`). Facade API v2
(M1) must land the projection (or `render_frame()`); `src/render` already
reads only through the `FrameSource` interface.

**flatc-rs bug found.** The TypeScript output for a vector of strings wraps
the element in an extra `__indirect` (`ByteBuffer.__string` already follows
the offset), so `AtlasComposite.layers(i)` returns garbage.
`art_table.ts` reads that vector directly; fix it upstream and drop the
workaround. The Python output of flatc-rs is model classes only (no
builder), so the atlas tool writes with the `flatbuffers` runtime and takes
every field slot from the `.fbs` (`fbs_slots.py`, unions = two slots).

### 8.2 Atlas tool and art table

`tools/mobile_atlas/build_atlas.py` reads only the existing sprite meta:
`data/sprites/actor_sprites.json` (enemy/NPC/pet/summon grids and anchors),
the player manifest's packed cells (`[w, h, left, top]` on the 320x240
canvas), `data/items/mounts.json` (mount bodies, rider layers and
`layer_orders`), `assets/skills/manifest.json` (FX frames and centres) and
the typed map frames (tiles, ground and scene objects). Every frame is
trimmed to its opaque box, box-filtered to 0.84 texels per source pixel,
deduplicated by content and packed (skyline, 1 px transparent border) into
2048x2048 WebP pages (colour q84, alpha lossless). A frame records its page
rectangle and its box in source pixels relative to the anchor, so the
renderer's world rectangles never depend on the atlas scale. Map scenery is
ordered by where it is first used, so neighbouring objects share pages.

Resampling matters: Lanczos rings at alpha edges and costs 39–45% more bytes
than the box filter (enemies 11.3 MB against 6.9 MB, player 4.9 against
2.7 MB) for no visible gain at 0.84.

**Prototype set (q84, scale 0.84):**

| Group | Source PNG | Source decoded RGBA | Atlas texels | Pages (packing) | WebP | Lossless ref |
| --- | --- | --- | --- | --- | --- | --- |
| 3 enemies | 12.8 MB | 783 MB | 26.9 M | 8 (0.82) | **6.9 MB** | 19.5 MB |
| — 万年树妖 (8000x4800, 800x600 cells) | | | 24.6 M | | ~6.3 MB | |
| — 蝙蝠 (240x180 cells, 4 sheet sizes) | | | 1.4 M | | ~0.35 MB | |
| — 山鸡 (median 3200x1920) | | | 1.0 M | | ~0.25 MB | |
| warrior-male, look 1, all 26 actions (clothes, weapon, shadow) | 3.2 MB | 111 MB | 7.4 M | 2 (0.94) | **2.7 MB** | 5.5 MB |
| mount 武士/001 + rider 武士/男 (骑站, 骑行) | 1.0 MB | 295 MB | 2.5 M | 1 (0.63) | **0.9 MB** | 2.0 MB |
| 杭州城 ground: 191 tiles + 202 ground objects | 9.6 MB | 135 MB | 19.4 M | 6 (0.78) | **3.5 MB** | 17.1 MB |
| 杭州城 scene objects (392 sprites, 1406 frames) | 21.2 MB | 742 MB | 48.4 M | 14 (0.84) | 11.0 MB | 33.9 MB |
| 杭州城 NPCs (61 sheets seen in the session) | 4.4 MB | 1.4 GB | 12.7 M | 5 | 4.7 MB | |

The art table for all of it is 320 KB. On the GPU the prototype set is 7x
smaller than the source sheets (3.4 GB of decoded sheets against 0.47 GB of
atlas texels: 7x for the enemies, 29x for the mount, 1.7x for the ground
tiles). The download shrinks less (WebP of trimmed frames against PNG of
whole sheets: 0.54x for the enemies, 0.84x for the player).

**Ground chunks are baked at runtime.** Baking 杭州城 offline into 1064
chunks of 1024x512 world px is 393 Mtexel and **136 MB** of WebP
(128 KB/chunk), against 3.5 MB for its tile and ground-object atlas. The
renderer bakes chunks from the atlas instead (§8.3).

**Full package, measured** (every frame trimmed, packed and encoded in
memory; `--set full --measure-only`):

| Group | Source PNG | Source decoded | Atlas texels | Pages | WebP at 0.84 | WebP at 0.6 |
| --- | --- | --- | --- | --- | --- | --- |
| enemies (201 sprites, 62,004 frames) | 201 MB | 27.9 GB | 551 M | 153 | 157 MB | 102 MB |
| NPCs (701) | 112 MB | 20.1 GB | 149 M | 43 | 47 MB | 30 MB |
| pets (123) | 69 MB | 13.2 GB | 203 M | 56 | 61 MB | 41 MB |
| summons (7) | 9 MB | 0.7 GB | 23 M | 7 | 7.5 MB | 5.0 MB |
| player (6 variants x 11 looks x 26 actions + glows) | 172 MB | 4.5 GB | 348 M | 93 | 157 MB | 102 MB |
| mounts and riders (30 mounts, 11 looks) | 62 MB | 10.0 GB | 147 M | 42 | 57 MB | 37 MB |
| skill FX (274) | 29 MB | 2.4 GB | 99 M | 29 | 27 MB | 18 MB |
| maps (92: tiles, ground and scene objects) | 228 MB | 4.3 GB | 407 M | 116 | 96 MB | 54 MB |
| **total** | **883 MB** | **83 GB** | **1,927 M** | **539** | **609 MB** | **389 MB** |

**This replaces the 150–250 MB estimate of §6.5: the complete offline set
of mobile atlases is 609 MB at scale 0.84 (389 MB at 0.6),** plus about
40 MB of audio and 3 MB of code, so a 完整版 APK is about 650 MB (today's
debug APK is 865 MB). Trimming saves GPU memory and decode time far more
than download bytes, because PNG and WebP already compress empty cells well.
The 40 MB base APK (WASM 1.9 MB, code 0.2 MB, art table 0.3 MB, 杭州城
14.5 MB, its NPCs 4.7 MB, six player variants at look 1 about 16 MB, the
starter mounts about 6 MB, UI) is about 45–50 MB at 0.84. At 0.6 the
same content is about 30 MB (estimated from the measured per-group 0.6/0.84
ratios, 0.56–0.68), so the base APK needs either scale 0.6 for its content
or a base subset (core actions only; other looks and actions streamed).
KTX2 (ETC2/ASTC) pages are not measured yet.
(Decision 4 was revised after these measurements: no base APK, the complete
APK only, so the base-subset figures above are no longer a target.)

### 8.3 Renderer spike

`src/render`: WebGL2 instanced quads (one instance = world rectangle, texel
rectangle, array layer, alpha; `gl_VertexID` corners). Atlas pages live in
the slots of one `TEXTURE_2D_ARRAY` sized to the byte budget (192 MB = 12
slots of 2048x2048); a page is fetched, decoded with
`createImageBitmap(premultiply)`, uploaded with `texSubImage3D` into a free
or least-recently-used slot, and only then drawn. Ground chunks (1024x512
world px, 860x430 texels) are baked from the tile and ground-object atlas
into layers of a second array texture (48 MB LRU, at most 2 bakes a frame).
Scene objects and actor layers are Y-sorted as `Uint32` keys
(`sortY << 16 | instance`) with the native typed-array sort. A frame is
**2 draw calls** (ground chunks; Y-sorted layer) plus one for animated
ground objects when any are visible. The facade is read once per revision
(`FacadeFrameSource`), never per frame.

**Conditions.** The dedicated Chrome 158 (CDP), emulated Pixel 10a:
915x412 CSS px, DPR 2.625 (backing store capped at DPR 2: 1830x824), touch,
Android WebView UA, in-memory context, cache disabled. Live local server
0.8.23 with `--debug-simulation` on a throwaway Redis, resume-token
accounts. 8 s windows of rAF intervals after an 8 s warm-up. The old APK
bundle ran unmodified with `/static` and `/nav` served from its own packs
and the base64 bridge reproduced, as in §2.

**Scene A, crowd** (50 entities: 20 山鸡, 12 蝙蝠, 4 万年树妖 from the combat
showcase, plus NPCs; 18 scene objects in view):

| Client | CPU | fps | p50 / p90 / p99 ms | > 33 ms | Long tasks |
| --- | --- | --- | --- | --- | --- |
| **spike** | x1 | 60.0 | 16.7 / 18.1 / 18.6 | 0% | 0 |
| **spike** | x4 | 59.9 | 16.6 / 18.4 / 18.7 | **0%** | 0 |
| **spike** | x6 | 60.0 | 16.7 / 18.2 / 18.7 | 0% | 0 |
| old APK, `'high'` | x1 | 4.5–16.8 | 65–250 / 67–267 / – | 86–100% | up to 31 (7.6 s) |
| old APK, `'high'` | x4 | 0.9 | 1149 / 1170 / – | 100% | 8 (8.8 s) |
| old APK, `'high'` | x6 | 0.6 | 1620 / 1787 / – | 100% | 6 (9.2 s) |
| old APK, `'low'` | x4 | 0.9 | 1118 / 1186 / – | 100% | 8 (8.5 s) |

With 万年树妖 in view the old bundle is main-thread bound (synchronous
decodes of the 8000x4800 sheets, long tasks of 0.25–1.8 s): `'low'`
smoothing no longer helps.

**Scene D, the diagnosis scene** (24 山鸡, same spot), reproducing §2.1:

| Client | x1 | x4 | x6 |
| --- | --- | --- | --- |
| **spike** | 59.9 fps, p90 18.1, 0% | 59.9 fps, p90 18.5, 0% | 59.9 fps, p90 18.5, 0% |
| old APK `'high'` | 18.4 fps, p50 50, p90 67 | 18.4 fps, p90 67, 98% | 18.4 fps, p90 67, 100% |
| old APK `'low'` | 60.0 fps, p90 17.9, 0% | 59.9 fps, p90 18.4, 0% | 47.1 fps, p90 33.4, 14% |

**Scene B, the densest view of 杭州城** (spike only; (16800, 18000): 97
scene objects + 39 actors = 141 quads):

| CPU | fps | p50 / p90 / p99 ms | > 33 ms | Render JS p90 |
| --- | --- | --- | --- | --- |
| x1 | 60.0 | 16.7 / 17.9 / 18.6 | 0% | 0.7 ms |
| x4 | 59.9 | 16.7 / 18.2 / 18.7 | **0%** | 0.7 ms |
| x6 | 60.0 | 16.7 / 18.1 / 18.6 | 0% | 0.9 ms |
| x6, walking | 57.4 | 16.7 / 18.5 / 34.3 | 2.4% | — |

While walking, the 12-slot page budget thrashed (46 page loads and 34
evictions in 8 s, 20 refused slots, 0.79 s of `texSubImage3D`): the scenery
pages of a dense block do not fit next to the actor pages.

**Memory.** Spike: JS heap 3.4–4.0 MB; textures allocated 192 MB (pages)
+ 48 MB (chunks); Chrome GPU process RSS 160–175 MB, footprint
407–462 MB. Old APK: JS heap 11–23 MB; GPU process RSS 572–872 MB,
footprint 826–1358 MB.

**Gate (x4: p90 ≤ 20 ms, < 2% over 33 ms): PASS** in every scene (p90
18.2–18.5 ms, 0%). The old bundle fails it (crowd 0.9 fps; diagnosis scene
`'high'` p90 67 ms).

**Not measured.** The desktop GPU is far stronger than a phone GPU and is
not throttled; the arm64 AVD tier did not run (the only AVD,
`medium_phone`, is the emulator another session owns) and the test
Pixel 10a was not touched. The GrapheneOS WebView JIT setting is unchecked.

### 8.4 Recommendation

**Go for option A**, on to M1. On the browser tier the batcher is
vsync-bound with a wide margin: under 1 ms of main-thread work and 2–3
draw calls per frame, where the old renderer spent 50–1800 ms. The B fallback stays open until
the same spike runs on the Pixel 10a WebView (with JIT on and off) and an
arm64 AVD, which is the M2 go/no-go as planned.

### 8.5 What remains for M2

Status after the first complete APK (§9): item 1 ran on the Pixel 10a
(no AVD); item 5 is done except skill FX and weather (names, HP bars and
the target ring are drawn); item 9 is done (the panel methods are in the
committed facade); item 2 is partly done (page budget by device memory, no
decode loop on overflow).

1. Device and emulator gate: the spike on the Pixel 10a
   and a free arm64 AVD, with `dumpsys gfxinfo`/`meminfo`; the WebView JIT
   check.
2. Page streaming (from the packs bundled in the APK into GPU memory;
   never over the network): per-region scenery page sets (or 1024x1024 scenery
   pages), uploads split across frames, prefetch of the ±512x±384 coverage,
   a device-memory budget, and a walking frame gate (scene B at x6 is
   at 2.4%).
3. Atlas size: choose the scale and quality per tier (609 MB at 0.84,
   389 MB at 0.6), measure KTX2 ETC2/ASTC (also 4–8x less GPU memory).
   No base-APK subset: decision 4 (revised) ships everything in one
   complete APK; 0.84 by default, 0.6 only if GPU memory forces it.
4. `render_frame()` from facade API v2 in place of `FacadeFrameSource`:
   the sprite key, profession, gender, equipment looks, mount id and
   action of every actor decided in Rust; verify direction rows against the
   source.
5. Missing draw layers: skill FX, names and HP bars, the target ring,
   weather; animated ground objects are drawn over the baked chunks rather
   than in map order.
6. Procedural art through the same atlas interface (paint `phone/`
   figures into runtime pages), selectable per device (decision 2).
7. Dynamic resolution (1.0 down to 0.75 when p90 > 20 ms), WebGL context
   loss, and the OffscreenCanvas worker where available.
8. Fix the flatc-rs string-vector reader. (The facade scene projection —
   `scene_view`, `map_scene`, `map_grid`, `on_map_resource` — landed in M1,
   `b13baaf87`; field names match `FacadeFrameSource`.)
9. Facade panel methods for M3: `mobile/` typechecks only in `src/render`,
   `src/app` and `src/world` today. `src/panels` still calls methods that
   exist only in the uncommitted pre-M1 facade — equipment v2 (inlay,
   recycle, refine, upgrade, the bag/craft moves), `allocate_stat`, and
   `DialogueView.portrait` — so `pnpm run typecheck` reports 42 errors in
   `BagEquipPanel`, `EquipmentModals`, `CharacterSkillsPanel` and
   `DialogueSheet` until M3 lands them (the 284 vitest tests pass).

---

## 9. First complete APK on the Pixel 10a (2026-11-29)

Branch `feat/mobile-apk` on `integration/parity-1122` at 9e1af679c. One
complete APK (decision 4), installed beside the old app as the test build
`com.xlqy.mobile.v2test` (「仙侣奇缘2 测试版」, debug build type). The phone:
Pixel 10a, Android 17, GrapheneOS, Vanadium WebView 152, Mali-G715
(`MAX_ARRAY_TEXTURE_LAYERS` 4096), `navigator.deviceMemory` 8, 8 cores. A
throwaway local server and Redis on the Mac (test accounts seeded as resume
tokens, `--debug-simulation`), reached from the phone through `adb reverse`;
the server's `XLQY_WEB_ORIGINS` held the app origin. Every number below was
measured on the device: in-page rAF and `performance.now()` marks read over
WebView CDP, `dumpsys gfxinfo`/`meminfo`, real touches through
`adb shell input` (and CDP `Input.dispatchTouchEvent` for two fingers), and an
observer client for the server's view of the hero.

### 9.1 What the build adds

- **Facade.** The equipment v2 panel methods (`recycle_*`, `inlay_*`,
  `refine_*`, `upgrade_confirm/close`, `move_bag_to_craft`,
  `move_craft_to_bag`) as thin wrappers: each applies the graphical client's
  optimistic half (`apply_optimistic_world_event`, through the new
  `WorldStore::apply_optimistic`) and sends the same typed command; the
  views (`SceneView.recycle/inlay/refine/upgrade/craft`) read the shared
  world states the server's snapshots fill. `DialogueView.portrait`. The
  panels call the existing `allocate_points` (it checks the free points).
  `pnpm run typecheck` is clean (was 42 errors).
- **Cast swing (found on the device).** A held stick re-aimed while a
  one-press cast was queued (dropping it) or right after the cast left, and
  the server refused that Run (移动被打断): it keeps the actor in its magic
  state for three source frames after the release. The stick now waits
  while a cast is queued and for `CAST_SWING_HOLD_MS` (320 ms: 240 ms plus
  one source frame) after a cast leaves; a tap in that window walks when it
  ends. A refused move under 定身/眩晕 now says why (`movement-locked`,
  定身或眩晕中，无法移动) instead of doing nothing.
- **Touch HUD and world input** (`ui/world/TouchHud.tsx`, `World.tsx`):
  the virtual stick (re-sent every 50 ms while held), 攻击, F1..F10 with the
  live cooldown sweep and seconds and the local verdict, status and target
  cards, 上坐骑/下坐骑, taps on the world (`tap_entity` on the front-most actor
  under the finger, else `tap_world`), toasts for every typed hero notice,
  and the dialogue, shop and revive sheets as a landscape panel that leaves
  the stick and the skill buttons usable.
- **Renderer.** Names, HP bars, the locked-target ring and the tap marker
  on a 2D overlay with cached label bitmaps (`render/overlay.ts`). Player
  composites take the actor's profession, gender and clothes/weapon looks
  (the atlas holds every look; the renderer swaps the layer sprites). No
  random stand-in sprite for an actor missing from the atlas.
- **Page cache (found on the device).** With the full atlas the 杭州城
  spawn view needs 22 pages; the 12-slot budget re-queued a decoded page
  that found no slot and dropped it from the in-flight set, so the queue
  filled with duplicates (530 pending) and the same pages were decoded again
  and again (582 decodes, 120 s of decode time). Now a page is fetched only
  when a slot can take it, a decoded page waits for a slot, stale requests
  are dropped, and the budget follows device memory (32 slots at 8 GB, 20 at
  4 GB, else 12; `?pages=N` overrides). Four decodes in flight.
- **Packaging.** `pnpm run atlas:full` (the full set at 0.84, gitignored
  `atlas-out/`), `scripts/pack-apk.mjs` (`pnpm run pack:apk`): the web bundle
  into `assets/web/`, everything else (art table and atlas pages under
  `static/atlas/`, typed map frames, navigation digests, music) into XLPK v1
  shards for `XlqyAssetPack.kt`. It fails on a JSON file or an off-origin
  URL in the bundle. Build with `VITE_XLQY_WS_URL` (the game server) and
  `VITE_XLQY_ATLAS_URL=/static/atlas`. 记住登录状态 (`take_login_store`,
  `restore_login` at start). Start-up marks (`[xlqy-mark]` in logcat) and
  `window.__xlqy` measurement hooks.

Tests: facade 176 unit tests (equipment windows, the cast swing, the
rooted stick), the facade-tier E2E against the real server (5 of 5;
one earlier run failed in setup when no observer spawned near the actor),
302 vitest tests (page cache residency, tap picking, looks, budgets, the
pack index), the client i18n literal ratchet, and `pnpm run typecheck`.

### 9.2 Size, install, cold start

| | |
| --- | --- |
| APK | **697.9 MB** (665.6 MiB): 4 uncompressed shards of 658.1 MiB (atlas 590.0 MiB: 539 pages and the 9.3 MB art table; music 37.7 MiB; map frames 27.8 MiB; navigation digests 2.6 MiB), web bundle 2.5 MiB (WASM 1.97 MB), dex 7.9 MB |
| Full atlas build | 278 s on the Mac (6 workers), 609 MB of WebP at 0.84 |
| Install | 12.7 s (`adb install`, USB) |

Cold start: force-stop, launch, the remembered login, until 杭州城 is
interactive (the view's ground chunks fully baked and no visible sprite
waiting for its page), three runs each, both at the 杭州城 creation spawn
(the 12-slot build never got there: see the page cache in §9.1):

| Build | Activity drawn | Page start | WASM ready | In world | Art table | First frame | **Interactive** |
| --- | --- | --- | --- | --- | --- | --- | --- |
| before (24 slots, 2 decodes in flight) | 1.23–1.33 s | 1.35–1.43 s | 2.30–2.41 s | 2.83–2.93 s | 3.49–3.64 s | 3.94–4.12 s | 7.41–7.52 s |
| after (32 slots, 4 in flight) | 1.06–1.10 s | 1.20–1.23 s | 2.12–2.20 s | 2.66–2.69 s | 3.31–3.43 s | 3.82–3.94 s | **5.72–5.93 s** |

About 2 s of the gap from first frame to interactive is decoding the
19–22 WebP pages of the view (290 ms each on the phone). The art table
(9.3 MB) costs about 0.7 s to fetch and decode.

### 9.3 Walking, taps, skills

**Stick** (4.5 s holds; device and observer agree on every final
position):

| Direction | Moving | Speed | Note |
| --- | --- | --- | --- |
| E | 100% | 209 px/s | |
| W | 100% | 215 px/s | |
| SW | 100% | 230 px/s | |
| N | 100% | 127 px/s | y covers half the px (64x32 cells) |
| S | 77% | 100 px/s while moving | reached a wall after 352 px, then stood (no jitter) |
| NE (into the city wall) | 12% | — | walked 96 px up to the wall, then stood |

No Stand between aims and no stutter on open ground (largest stall 0 ms);
the hero stops 51–263 ms after the finger lifts.

**Taps.** Ground taps stop 10 and 27 px from the tapped point. A tap on
天一居士 walks into talk range (184 px) and opens the dialogue 0.9 s after
the tap; the header ✕ closes it.

**Skills and attack** (a level-1 武士 against 山鸡):
- Tapping a 山鸡 locks it (target card and ring) and starts the basic
  attack: its server HP falls 84 → 82 → 81 (and 84 → 77 in the fight
  scene of §9.4).
- F1 standing: cast at once, the cooldown sweep and seconds show 0.34 s
  after the press.
- One press while running: (a) after a ground tap, F3 queues, the hero
  stops 0.41 s later and casts; (b) holding the stick (two fingers over
  CDP), F4 queues, the hero stops (0.76 s, at the next path point), casts
  and walks on 0.74 s later with the stick still held, no 移动被打断. Before
  the swing fix the same press drew 移动被打断.
- Refusals show their reason as a toast: 怒气不足，无法使用该技能 (斗神附体),
  重复使用该技能需要一定时间间隔 (a second press while cooling), 需要施法目标.
  A press during the cast's own server round trip is ignored, as in the
  source.
- 攻击 swings at the locked target (HP 76 → 75).

### 9.4 Frame rate

In-page rAF intervals over 10 s per scene, plus `dumpsys gfxinfo` (HWUI
frame time of the app window). Gate: p90 ≤ 20 ms and < 2% of frames over
33 ms.

| Scene | fps | p50 / p90 / p99 ms | > 33 ms | Long tasks | Render JS p90 | gfxinfo p90 / janky | Gate |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 杭州城 idle (20 actors) | 59.4 | 16.7 / 16.7 / 16.8 | 0.34% | 0 | 2.2 ms | 9 ms / 0.17% | **PASS** |
| walking (stick, 4 legs) | 59.8 | 16.7 / 16.7 / 16.8 | 0.15% | 0 | 1.8 ms | 10 ms / 0.15% | **PASS** |
| fight (3 山鸡, taps, 攻击, F1..F4) | 58.9 | 16.7 / 16.7 / 16.8 | 0.17% | 0 | 1.9 ms | 19 ms / 1.53% | **PASS** |
| crowd (54 actors: M0 scene A spawn) | 58.9 | 16.7 / 16.7 / 16.8 | 0.68% | 3 (max 63 ms) | 2.0 ms | 13 ms / 0.33% | **PASS** |

With 24 page slots the crowd thrashed (77 evictions in 10 s): 57.1 fps,
p99 33.4 ms, 1.4% over 33 ms (still inside the gate). The old APK measured
19 fps (p50 50 ms) in the diagnosis scene on an emulated phone (§2.1).

**WebView JIT: on.** A 2×10⁷-iteration integer loop takes 79 ms and a
10⁷-element typed-array pass 55 ms (an interpreter-only V8 is 10–20x
slower); WebAssembly is available. No phone setting was changed.

### 9.5 Memory

An 11-minute play soak with a fresh character: stick walks along open
directions (60% of the time), ground taps, and fights against two 山鸡 with
taps, 攻击 and F1..F4 while the hero had more than 120 HP; the hero crossed
杭州城 from (8142, 7777) to (14880, 8304) and back, 95 page loads and 63
evictions. `dumpsys meminfo` of the app (the WebView's GPU work is in the app
process) and of its WebView renderer process, the JS heap over CDP, and the
frames of each minute:

| Minute | App PSS | Graphics | Java heap | Renderer PSS | JS heap | fps | p90 ms | > 33 ms | Long tasks | Pages (loads, evictions) |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 1133 MB | 916 MB | 34.1 MB | 212 MB | 13.8 MB | 59.9 | 16.7 | 0% | 0 | 18/32 loads 18 evict 0 |
| 1 | 1040 MB | 837 MB | 28.2 MB | 218 MB | 12.3 MB | 59.8 | 16.7 | 0.08% | 0 | 30/32 loads 30 evict 0 |
| 2 | 1022 MB | 817 MB | 27.9 MB | 239 MB | 13.8 MB | 60 | 16.7 | 0% | 0 | 32/32 loads 32 evict 0 |
| 3 | 1040 MB | 837 MB | 27.9 MB | 222 MB | 11.3 MB | 60 | 16.7 | 0% | 0 | 32/32 loads 36 evict 4 |
| 4 | 1020 MB | 818 MB | 27.9 MB | 231 MB | 10.9 MB | 59.8 | 16.7 | 0.08% | 1 | 32/32 loads 42 evict 10 |
| 5 | 1019 MB | 817 MB | 27.9 MB | 233 MB | 13.4 MB | 59.9 | 16.7 | 0% | 0 | 32/32 loads 46 evict 14 |
| 6 | 992 MB | 790 MB | 28.0 MB | 224 MB | 11.4 MB | 59.9 | 16.7 | 0.06% | 0 | 32/32 loads 53 evict 21 |
| 7 | 996 MB | 794 MB | 28.0 MB | 228 MB | 11 MB | 59.6 | 16.7 | 0.2% | 2 | 32/32 loads 64 evict 32 |
| 8 | 995 MB | 793 MB | 27.9 MB | 227 MB | 10.7 MB | 59.9 | 16.7 | 0.03% | 0 | 32/32 loads 68 evict 36 |
| 9 | 993 MB | 791 MB | 27.9 MB | 234 MB | 13.2 MB | 59.8 | 16.7 | 0.06% | 0 | 32/32 loads 77 evict 45 |
| 10 | 998 MB | 796 MB | 28.0 MB | 231 MB | 10.7 MB | 59.9 | 16.7 | 0% | 0 | 32/32 loads 85 evict 53 |
| 11 | 992 MB | 790 MB | 28.0 MB | 234 MB | 12.1 MB | 59.8 | 16.7 | 0.06% | 0 | 32/32 loads 95 evict 63 |

**No growth.** The app's PSS falls from 1133 MB to 990–1000 MB after the
first minutes and stays there (Graphics 790–837 MB: the 32-slot page array
is 512 MB, the chunk array 48 MB, plus the window and canvas buffers); the
renderer process holds 222–239 MB from minute 2; the JS heap stays at
10.7–13.8 MB; Java heap 28 MB. 39,501 frames: 59.6–60 fps every minute, at
most 0.2% over 33 ms, 3 long tasks in 11 minutes.

With 24 slots the app's PSS was 896 MB (Graphics 686 MB).

### 9.6 Network

Recorded over CDP from a reload through the remembered login, the world and
three stick walks: **31 requests, every one from
`https://appassets.androidplatform.net`, all 200** (index.html, 4 bundle
files, 4 procedural-art tables, 1 navigation digest, 1 map frame, the art
table, 19 atlas pages), and one connection elsewhere: the game server's
binary WebSocket. Zero downloads leave the app.

### 9.7 Known gaps

- **Fixed after the first report: a hero that could not move, silently.**
  The 杭州城 fallback and 回城复活 point (6500,8400) — used for a dead
  character's save, 回城复活 without a return point, and old rows — is a wall
  cell. The server repaired it to the nearest passable cell, (6496,8432): a
  two-cell pocket walled on three sides whose only on-foot exit is the cell
  铁铺掌柜 (6587,8428) stands on. The source FindPath (client and server)
  treats a standing actor's cell as an obstacle, so every route out failed
  and the walker stood without a word; desktop players hit the same pocket.
  Reproduced against a fresh local server by saving a character at
  (6500,8400) (`Relocating … to (6496,8432)`, then no packet for the stick or
  a tap) and in Rust from the recorded frames. Fixes: the server repairs a
  blocked or sealed position to the nearest *open* point (passable and
  reaching at least 24 cells on foot past standing actors), also for saves
  already in a pocket; `xlqy-movement` flags a route with no way
  (`take_route_unreachable`, at most once per 2 s) and both clients report it
  (touch HUD 无法到达, desktop chat 无法到达目标位置). Tests: real-grid server
  tests, movement and facade tests on the real 杭州城 grid, a desktop
  walk-system test, and a facade-tier E2E that saves a character at the
  fallback and walks it.
  Since 3.0 nobody occupies a cell any more: standing characters block no
  route, so this pocket has a way out.
- Skill FX, weather and the attack/cast pose of the hero (fx actor ids are
  matched against `''`) are not drawn; mounts always use mount look 001.
- Music is bundled but not played; the procedural-art option is not
  selectable in the UI.
- The equipment and character panels (`src/panels`) typecheck and call the
  facade but are not wired into the HUD (M3); 背包, 技能, 任务 and 聊天 have
  no HUD buttons yet.
- Cold start is 5.7–5.9 s to an interactive 杭州城 (target 3 s): page
  decodes dominate; KTX2 (ETC2/ASTC) pages would skip the decode and cut GPU
  memory 4–8x.
- GPU memory: 32 page slots are 512 MB of textures (Graphics 871 MB in the
  app's PSS). Scale 0.6 was not needed on this phone.

---

## 10. M3: HUD menu and panels (2026-11-30)

Branch `feat/mobile-m3` on `integration/parity-1122` at f0b1df98d (the
commit production runs). M3's bar (§6.8): every HUD control maps to a facade
action, and the panels are reviewed in a phone viewport.

### 10.1 What the build adds

- **Menu row and quick modes** (`ui/world/Panels.tsx`): 背包, 角色, 任务,
  社交, 日常 and 设置 in a row at the top right; 挂机 and 上坐骑/下坐骑 above the
  stick. Every button is 44x44 CSS px. The status card opens 角色, the map pill
  opens the region map (寻路), and the chat strip opens 社交.
- **Panels** (`src/panels`, seeded from the v0814 app in M0): one modal panel
  at a time. Windows the server opens (宝石镶嵌, 回收, 洗练, 升级, the
  warehouse) show by themselves. 挂机 is a panel around the source assistant's
  settings (`AssistantPanel.tsx`), with 开始/停止挂机 and its statistics.
- **Redraw rate:** panels re-render at most every 100 ms
  (`useThrottledSnapshot`) instead of on every server frame. This stands in
  for the per-section revisions of §6.4, which the facade does not expose.
  The first change after a quiet spell, such as a tap's answer, shows at
  once.
- **Back:** `window.__xlqyHandleBack`, which the shell already called, and
  Escape in a browser. Each press closes the top sheet in this order: an
  equipment window, the open panel, the warehouse or shop, then the dialogue.
  When nothing is open it returns false, so the shell says 再按一次退出.
- **Quick-bar editor (装配):** asks which of F1..F10, showing what each key
  holds, then calls `quick_bar_assign(skill, slot)`. 卸下 clears a bound
  skill. (v0814 always wrote F1.)
- **Pick rule (found in review):** the server drops life and passive skills
  from the quick bar without an answer (`life-skill-requires-operation`).
  The facade now applies the skill window's own rule,
  `xlqy_core::skill_view::pick_refusal`, the one the desktop skill window
  uses (Skill.cpp:135-157).
  - `SceneSkillView.pick_refusal` carries the notice, and `quick_bar_assign`
    refuses with it (`quick-bar-pick-refused`) without sending anything.
  - 装配 on 采集 or 剥取 shows 此技能无需拿起，在生活技能窗口中可以直接使用.
- **Quick items:**
  - Five slots above the skill grid. A tap calls the new facade
    `use_quick_item(slot)` (`C2sUseItem` on the Quick container).
  - 背包's 快捷栏 button puts a usable item in the first free slot with
    `move_bag_to_quick` (`MoveItem` Bag -> Quick). The server keeps only
    usable kinds and answers anything else with 快捷栏只能放入可使用的物品.
  - `move_quick_to_bag` is the way back.
- **Original icons:** `tools/mobile_atlas/build_icons.py` (`pnpm run icons`)
  copies the 1145 item icons and the 166 learnable-skill icons (2.2 MB of
  PNG) to `public/static/icons`.
  - `vite build` copies them to `dist/static`, and `pack-apk` packs them, so
    nothing is downloaded.
  - The skill id -> file table is a generated TypeScript module, never JSON.
  - Bag, equipment, shop, warehouse, the skill list and the F1..F10 slots
    draw them. The procedural `IconCanvas` is gone from the HUD.
- **HUD additions:**
  - an EXP bar on the status card;
  - a buff strip, where a tap shows the hint;
  - the chat strip narrowed so it no longer runs under the skill grid.
- **Settings:** no view zoom. The atlas is drawn 1:1 at the 0.84 render
  scale, and a wider view would raise the page working set past the device
  budget. The panel shows the frame rate, the resident atlas pages and
  退出登录.
- **Clean-up:**
  - `titanium.css` lost its global `*`, `html/body/#root` and safe-area rules,
    which overrode `theme.css`, and the old app's unused HUD classes.
  - The portrait-era sheets `Hud`, `Quests`, `Skills` and `MapSheet`, the
    unused `ShopPanel`, panel `DialogueSheet` and `Minimap`, and the
    `WarehouseSheet` were removed.

### 10.2 Tests

- **Facade:** 182 unit tests.
  - New: a life skill and a passive skill are refused with the skill window's
    notice and send nothing.
  - New: an attack skill binds.
  - New: the scene rows carry `pick_refusal`.
- **Mobile:** 324 vitest tests. New in `test/ui`:
  - the menu row;
  - which panel shows;
  - a server window without a panel;
  - item icons;
  - the F1..F10 picker and 卸下;
  - 装配 on a life skill;
  - back order and the shell hook;
  - the 100 ms redraw coalescing;
  - icon paths;
  - quick-item use, the empty-slot hint and 快捷栏;
  - the EXP bar.
- `tools/mobile_atlas/test_build_icons.py`: 3 tests.
- **Browser-tier review (39 of 39):** `test/review/panels-review.mjs` drives
  the built page, emulating a Pixel 10a (915x412, DPR 2.625, touch), in the
  headless E2E Chrome. It runs against a throwaway server on its own temp
  SQLite file through the facade-tier harness (`run.sh`, a resume-token
  account) and checks:
  - every menu button is 44 px, is tapped at its drawn position (a real mouse
    event that hit-tests the layout), opens its panel, and back closes it;
  - every panel fits the screen without sideways overflow;
  - the HUD's nine controls do not overlap and stay on screen;
  - the status card, map pill and chat strip open their panels;
  - item icons load;
  - 装配 on 剥取 shows the notice;
  - 装配 binds 捕捉宠物 to F5, the server's quick bar agrees, and the HUD F5
    shows its icon;
  - 快捷栏 puts 新手大礼包 in a quick slot on the server, and a touch on that
    slot uses it.
- **Device tier (43 of 43, Pixel 10a).** The same review on the phone
  (§6.7 tier 4), run by `test/review/run-android.sh` (`pnpm run
  review:android`):
  - `scripts/build-e2e-apk.sh` builds the E2E APK, `com.xlqy.mobile.v2e2e`
    (「仙侣奇缘2 E2E」, `-PxlqyE2e=true`). It is the complete APK with a CSP
    that admits a local test socket, and it keeps its own storage beside the
    test build. It is never handed to players.
  - The phone reaches the throwaway server through `adb reverse`. The server
    allows the app origin, and the app is started with the `ws` extra.
  - `test/review/android.mjs` clears the E2E app's own data, attaches to its
    WebView over the DevTools socket, and taps with `adb shell input`. Real
    touches go through Android's input pipeline into the WebView.
  - Two probe touches, swallowed by the page, fit CSS to screen pixels: the
    WebView fills the 2424x1080 screen at 923x411 CSS, DPR 2.625, scale
    2.626, offset under 1 px.
  - The 39 browser checks all pass with real touches.
  - Device-only checks:
    - frame pacing in the world while idle, and again with the bag panel
      open (60 fps, p90 16.7 ms, max 17 ms, no frame over 33 ms; gate p90
      ≤ 20 ms and under 2% over 33 ms);
    - a 2.5 s finger drag east on the stick walks the hero 402 px east. This
      is the app's own position, not an observer's.
  - About 40 s a run, plus about 20 s to install the APK.

- **Flows review (18 of 18 on the phone, 12 of 12 in the desktop Chrome).**
  `test/review/flows-review.mjs` covers gameplay flows end to end with real
  taps. Pass or fail reads only what the server sent back. `run-android.sh`
  runs it after the panels review, each against its own throwaway server.
  `XLQY_FLOW_PARTS` picks parts; without `account` the hero enters with the
  seeded token.
  - **Account:** through the screens: 注册新账号 with an account and password
    made up for the run, 创建角色 (门派 and 性别 chips, a Chinese name),
    进入游戏, 退出登录, then 登录 with the password. The server's character
    list keeps the character and the second entry works.
  - **Fight:** `/debug/simulation/combat/showcase` puts a 红蝴蝶 next to the
    hero. A real tap where the monster is drawn locks it (target card) and
    the server's HP falls (50 → 43). F1 (鸠摩罗什刃, no mana cost at level 1)
    takes it 43 → 21. 攻击 finishes it: the server removes the monster and
    the experience rises (0 → 21).
  - **Task:** `/debug/simulation/dialogue/showcase` puts 新手指导员 next to
    the hero.
    - A tap walks the hero to the NPC and opens its dialogue.
    - Answering it puts 【启缘篇】 in the server's task list, and the 任务
      panel shows it.
    - 结束对话 closes the dialogue in three presses: two pages, then the
      游戏帮助 menu, which takes it as 取消.
  - **Device only:**
    - After 10 s in the background (HOME, then a launch without extras) the
      page is the same one: no reload, still connected, and a ground tap
      walks.
    - The Android back key closes an open panel.
    - One back with nothing open stays in the game (the page's hook answers
      `false`), and a second back within 2 s closes the app.
  - **Kit:** the CDP, device and check plumbing is shared in
    `test/review/kit.mjs`. On the device, text entry is a real tap on the
    field, the soft keyboard, `adb shell input text` for ASCII, DevTools
    insertion for Chinese, and back to close the keyboard. Screenshots are
    `adb screencap`, because the WebView's own capture waits for a new
    compositor frame and can hang on a still screen. Every DevTools call
    times out after 20 s.

### 10.3 Found by the device E2E (fixed)

- **The NPC dialogue could not be closed.** On 新手指导员's 游戏帮助 menu (a
  cancellable table), ✕, 结束对话 and the Android back key all sent a generic
  Close. The server's table and input capabilities accept only
  Choose/SubmitInput or Cancel (`task_ir.rs`), so it answered 对话响应无效 and
  the dialogue stayed open. The back hook therefore always claimed the
  press: after talking to that NPC, the back key could never leave the
  game.
  - Fix: in the shared `xlqy_app::dialogue_response`, 结束对话 on a table or
    input that allows 取消 is Cancel (two new tests). The desktop and the web
    companion share that builder; the fix is on this branch only.
- **结束对话 was off screen on a long menu.** In landscape the dialogue sheet
  scrolls (content 356 px in a 220 px sheet), and the 取消/结束对话 row sat
  below the fold under the 攻击 button. The row is now pinned to the
  sheet's bottom, as the header is pinned to its top.
- **Seen once, not reproduced:**
  - After 注册新账号 on the first launch after an install, the page sent
    nothing on its new socket for 5 minutes, until the server dropped the
    idle connection; the reconnect then registered.
  - Four later runs registered in under 0.1 s.
  - The review now saves the phone's log on any failed part, so a repeat
    leaves evidence.

### 10.4 Known gaps

- The task chip and the minimap of §6.4 are not built, and 打坐 has no
  facade action. The region map (寻路) is reached from the map pill.
- Screenshots of the review are kept with the run but were not inspected by
  eye in this session. The geometry checks and the device tier stand in for
  that; the panels still need a human look on the phone.
- The facade-tier E2E (stick, cast while running, refusals) still runs in
  Node, not in the APK's WebView. On the device, the stick is covered by one
  drag and casting by one F-key press on a standing hero.
- Not covered on the phone yet: death and revive, shop, warehouse, the
  equipment windows, trade, team, guild and sending chat, 寻路 to a target,
  上坐骑/下坐骑, starting 挂机 on the server, a slow link, long-play memory, and
  an APK upgrade install.
- Skill FX, weather, attack poses, mount looks, music and the 3 s cold
  start remain as in §9.7.

## 11. The owner's first play on the phone (2026-11-30)

The owner played the M3 test APK against production and reported eight
problems. The phone draws with its own WebGL2 renderer and atlas pipeline,
not the desktop's Bevy renderer, so looks, facing and the ground were
reimplemented and drifted from the desktop's rules. Each fix below is
pinned by a test.

### 11.1 Causes and fixes

| Report | Cause | Fix |
| --- | --- | --- |
| A mage looks like a warrior | `playerVariant` matched 法/道 in the 门派 label, but the server sends 释家/道家/儒家, so every 儒家 (mage) fell through to the warrior body | Other players use the facade's own sheet (`orig_sheet` `player/mage-female`, what the desktop draws); otherwise 释家 → warrior, 道家 → taoist, 儒家 → mage |
| Unarmed players hold a sword | `equipmentLooks` turned weapon 0 into 1 | Weapon 0 draws no weapon layer; clothes stay at least 1 (as `frames/player/render.rs`) |
| Walking facing is wrong | The facade sends a remote actor's last stop facing (the desktop projects facing from its motion track), and the hero's direction under 前往 is stale | While an actor runs, it faces its own travel, measured over at least 32 px (positions step on the 64x32 cell grid), with the source tangent bands (`sourceDirectionFromVector`) |
| Black lines on the map | The ground bake sampled tiles to the edge of their atlas frame. The atlas pads frames with a transparent texel, and the 860x430 chunk grid puts tile edges on half and quarter texels, so linear filtering pulled 25-50% transparency in and the black clear showed through. Measured on the phone in a 杭州城 field: dark lines every 430 px (0.51-0.66 of the neighbouring columns); none after the fix | Tiles sample half a texel inside their frame (`TILE_INSET`); no atlas rebuild |
| Ten skills on the bar | | The HUD shows F1..F4 (60 px); the 装配 picker offers F1..F4 |
| 攻击 is a plain attack | The facade cast "the first ready skill" of F1..F10, one press per action | One 攻击 press starts the facade's auto attack: F1..F4 (or the 挂机助手 order) in turn as each is ready, a basic attack while none is (the server repeats the swing), until the target dies or the stick, a ground tap or a tap elsewhere ends it; the button lights while it runs |
| A dialogue from the bag hides behind it (土地卷轴) | The bag panel stayed open over the dialogue sheet | A dialogue that opens closes the open panel |
| No minimap | | 小地图 as the desktop draws it: the map's own minimap image (world / 16, shipped beside the map frame, about 27 MB), a 160x120 window around the hero, hero, NPC and player dots; a tap opens 寻路 |
| No monsters outside 杭州城 | Not reproduced: in a 杭州城 field on the test phone with the full atlas every monster draws (17 of 17), and production runs the same server data | A page whose fetch or decode failed (out of memory on a busy phone) was never retried, hiding every sprite on it for the session: now retried with backoff. Chests and resource nodes with only a 死亡 action now draw it. 设置 shows 等贴图 / 无图 / 加载失败 counts |

### 11.2 Tests

- **Facade:**
  - auto attack: F1..F4 in turn and never F5, one swing that the server repeats, the stick ends it, the target's death ends it;
  - relocation tests skip without the original map.
- **Mobile units:**
  - looks from the 门派 label and from the facade's sheet;
  - bare hands;
  - the 8-direction facing bands;
  - the minimap window and image path;
  - a failed page retried once due.
- **Reviews (browser and device):**
  - the HUD shows F1..F4;
  - the minimap draws the map image;
  - in a 杭州城 field (the flows review moves the hero there), the drawn screen has no column or row darker than 0.8 of its neighbours, and on the phone every monster around the hero is drawn (11 of 11);
  - a dialogue from the bag comes to the front;
  - another 儒家 player (driven from Node next to the hero) draws with the mage body and faces where it runs (within one octant of its own facing);
  - one 攻击 press lights the button and fights the monster to its death.

### 11.3 Still open

- **Remote motion:** the facade keeps no remote presentation. Monsters and other players jump between the positions the server reports instead of moving along their plans, and facing is read from that travel. The desktop's `RemotePresentation` should move into the shared core.
- **尺素仙笺:** using it from the bag does nothing on the phone, with no window and no notice.
- **Field monsters on production:** the cause is not confirmed. The 设置 counts say which of these it is:
  - art never resolved (无图);
  - pages still loading (等贴图);
  - pages failing (加载失败).

### 11.4 Talking to NPCs on touch (对话)

Picking a small NPC out of a crowd with a finger is unreliable, so the HUD
offers the NPCs instead (`ui/world/Talk.tsx`). The owner asked for this on
2026-11-30.

- **Button:** 对话 sits above 攻击 and names the chosen NPC, with its task
  mark (？/！). A press walks the hero there and opens the dialogue
  (`tap_entity`, the source DoWithObject talk).
- **Reach:** the talkable NPCs (the facade's `tap` `talk`, not dead) within
  640x320 world px of the hero, about one screen, nearest first.
- **Choice:** the nearest NPC by default. It stays chosen while in reach, so
  it does not jump around as the hero moves.
  - ⇄ (above 对话's left edge, shown with two or more NPCs in reach) steps to
    the next by distance and wraps round.
  - A tap on an NPC in the world also chooses it, and talks as before.
- **Marking:** a dashed gold ring marks the chosen NPC in the world. The red
  ring stays the locked enemy's.
- **When hidden:** with no NPC in reach, while a dialogue or shop sheet is open
  (it covers that corner), and while the hero is dead.
- **Tests:**
  - units: reach, order, keeping the choice, cycling, the press and ⇄;
  - the flows review reaches 新手指导员 through ⇄ and opens its dialogue
    with 对话;
  - the panels review keeps both buttons clear of every other HUD control.

## 12. Native Godot client (2026-12-07)

The phone client is now native: a Godot 4.7 UI (`mobile/godot`) over a Rust
GDExtension (`client/crates/godot-client`, crate `xlqy-godot`) that reuses the
shared client crates. There is no WebView and no WASM on the phone. The APK
carries every asset and the app never downloads one; the only download is a
logic update (§13). Play itself uses only the game WebSocket.

### 12.1 Emulator E2E

- `mobile/test/e2e/*.e2e.test.ts`, 16 suites, run with
  `pnpm run test:e2e` in `mobile/` against `emulator-5554`
  (`XLQY_ANDROID_SERIAL`; a physical serial also needs
  `XLQY_ALLOW_PHYSICAL_DEVICE=1`).
- The harness starts a throwaway server (`server/target/release/server`,
  seeded by `examples/seed_test_world`) on a temp SQLite file and reaches it
  from the emulator through `adb reverse`. It drives the app over the
  debug-only E2E RPC (`--xlqy-e2e-port`, app port 19777, `adb forward`) and
  taps with `adb shell input`.
- **The harness does not install the APK.** Build it with
  `scripts/build-e2e-apk.sh` and install it first
  (`adb install -r android/app/build/outputs/apk/debug/app-debug.apk`);
  otherwise the suites test whatever build is on the emulator.
- **Second player.** Suites 02, 03, 09, 10 and 11 need another player. It is
  the same Godot project and GDExtension run headless on the host
  (`godot --headless`, `XLQY_GODOT_BIN` to override), driven over the same
  E2E RPC as the phone. Each peer gets its own temporary `HOME`, so its
  `user://` data never touches a real profile. It needs the host build of the
  GDExtension, which `scripts/prepare-godot-android.sh` writes to
  `mobile/godot/bin/`. No browser is involved.

The E2E control port (`127.0.0.1:19777`) opens only when the launch intent
carries `e2e_port`, which the harness always sends; a debug build started from
the launcher (such as a test build that plays on the live server) does not
listen. `/health` reports the package, and the harness stops if another app
holds the port.

### 12.2 Release signing

A release APK is signed only with the project's release key, which lives
outside the repository. Players install a new APK over the old one, and
Android accepts that only with the same key, so the release is never signed
with a machine's debug key. `scripts/build-release-apk.sh` refuses to run
without:

| Variable | Meaning |
|---|---|
| `XLQY_ANDROID_KEYSTORE` | Path to the release keystore. |
| `XLQY_ANDROID_KEYSTORE_PASSWORD` | Keystore password. |
| `XLQY_ANDROID_KEY_ALIAS` | Key alias (default `xlqy`). |
| `XLQY_ANDROID_KEY_PASSWORD` | Key password (default: the keystore password). |
| `XLQY_ANDROID_CERT_SHA256` | The release certificate's SHA-256 (lowercase hex, as `apksigner` prints it). The script checks the built APK against it and fails on any other signer. |

### 12.3 Storage and background

- App data is excluded from cloud backup and device transfer
  (`res/xml/data_extraction_rules.xml`): it holds the login resume token.
- In the background the socket keeps the link and reads every 100 ms instead
  of every 4 ms.

### 12.4 Map drawing

The native client draws the world itself (`world_scene::draw_world`), so it
must match the desktop client's map rules. What it shares or mirrors:

- **Object images.** Map files store object sprites as the source references
  `/png/source/image/...` (and `/png/source/tile/...`). The texture cache
  sends those through the shared `package_assets::relative_path`, which maps
  them to the exported `img/...` and `tiles/...` files, as on desktop. Effect
  frames placed as map objects (`/png/source/magic/...`, e.g. portals and
  聚气) are exported under their own path and load as they are.
- **Texture budget.** 128 MiB of decoded textures. 杭州城's spawn needs about
  127 MiB (211 textures) once objects draw; at the old 64 MiB the animated
  objects' frames were evicted and decoded again every cycle.
- **Object animation.** The per-object source clocks live in
  `client/src/game_render/map/object_clock.rs`, compiled by both clients:
  one frame every `(间隔 + 2) × 40 ms`, frozen far off screen, animating only
  after the object has been on screen once. While a new frame decodes, the
  last loaded frame stays on screen.
- **Camera.** `world_scene::view_geometry` is the one view used for drawing,
  tap picking and the E2E report. A map narrower or shorter than the view
  zooms in just enough to fill the screen; the view's top-left stays inside
  the map (source `KmMap::MoveTo`).
- **Markers.** Portals show only their destination label, in draw order.
  The locked target gets the animated `ui/click-marker` ring, hidden for
  corpses and stealthed targets. There is no ground-tap marker because a
  ground tap does not walk on the phone (movement is the D-pad).

- **Walking.** The hero is drawn, and the camera aimed, at
  `Walker::display_pos` (between the last two 40 ms movement ticks), as on
  desktop. Drawing the tick position froze about half of the 60 Hz frames
  while walking. The report's `player.motion` counts frames drawn while
  walking and how many left the hero in place; suite 03 keeps that share
  under 20%.
- **Map search (九州舆图).** The NPC list is the source `KmSearchNpc` list
  (`xlqy_core::project_npc_search`: friendly NPCs, one row per name), and only
  the rows inside the scroll view exist as buttons. 杭州城 has 346 rows;
  building them all froze the phone for 11–15 s.
- **Stage-clear fireworks (过关特效).** The shared `xlqy_core::fireworks` show
  (`docs/stage-clear-fireworks.md`) is painted like the desktop: sparks with a
  halo, streak and core, burst flashes and the gold title ribbon, on the
  800×600 plane fitted to the screen. The glow uses normal blending (the
  world canvas cannot switch to additive per shape). The report's `fireworks`
  section lets suite 12 check the show and its title.

Deliberate differences: the 20:9 screen is filled (cropped), not letterboxed,
and pinch zoom reaches 2×. Weather is not drawn yet.

The E2E render report counts what the last frame drew: `map.background`
(tiles in view / drawn / failed), `map.objects` (objects in view / drawn /
failed) and every failed texture. Suite 01 requires every tile and object in
view of 杭州城's spawn to be drawn with none failed; suite 03 checks 天目山.

## 13. Logic updates (2026-12-07)

The owner's rule (§0): no store, no new APK for a logic change, assets never
change. So the APK is split in two:

| Part | Ships in | Changes by |
|---|---|---|
| Shell: Android activity, Godot engine, `scenes/Boot.tscn` + `scripts/Boot.gd`, every asset (XLPK shards) | the APK | a new APK only |
| Logic: `libxlqy_godot.so` (all Rust: protocol, rules, drawing) and the scripts pack (the Godot export of `mobile/godot`) | the APK (its built-in logic), then `files/logic/versions/<seq>/` | a logic update |

### 13.1 Starting a version

`scenes/Boot.tscn` is the main scene. Before any game script runs,
`Boot.gd` reads `files/logic/state/boot.cfg` (Godot `ConfigFile`):

```text
[logic]
seq=12          ; installed version to load, 0 = the APK's logic
fallback=11     ; version to use when seq fails, 0 = the APK's logic
bad=[13]        ; versions that failed to boot, never used again
attempts=0      ; starts of seq that have not got going yet
```

- For `seq > 0` it loads `versions/<seq>/logic.zip` with
  `ProjectSettings.load_resource_pack(..., true)`, then the extension
  `versions/<seq>/xlqy.gdextension`, whose library path is the plain file
  `libxlqy_godot.so` beside it. Otherwise it loads `res://xlqy.gdextension`.
  The APK's own `.godot/extension_list.cfg` is empty, so the engine loads no
  library before Boot decides.
- Official export templates refuse `--main-pack` from outside the APK, and a
  library inside a pack cannot be opened (`dlopen` needs a file), hence this
  layout.
- **A new APK over an old app** keeps the app's files, so also its installed
  updates. Boot forgets every `seq` and `fallback` that is not newer than the
  APK's own `logic_seq` before it chooses: an app of 2.0 that had updated to
  56 otherwise went on running 2.0 logic inside the 3.0 APK, and could not
  connect. APKs before 3.0.5 lack this rule; a logic update newer than 56
  repairs them, and the update code then drops their old fallback.
- Every start counts one attempt before loading. The logic clears the count
  on its first snapshot from the bridge (not on login, so offline starts do
  not count against a good version).
- **Rollback.** A version that fails to load its scripts or library, or that
  has used `MAX_ATTEMPTS` (2) starts without clearing the count, goes to
  `bad`. Boot then uses the fallback, else the APK's logic, and restarts the
  process when the failed load may already have replaced scripts. The
  APK's logic is always the last fallback, and an update never replaces
  `Boot.gd`: the APK's Boot runs before any pack is loaded.

### 13.2 Checking and installing

`client/crates/godot-client/src/logic_update/` runs one check per process,
on Android only, in the background thread `xlqy-logic-update`. It reuses the
desktop launcher's update code (`xlqy-launcher-core`,
`docs/installer-launcher-design.md`): root-signed key set, signed channel pointer, signed manifest,
content-addressed zstd blobs, every digest checked, staged install with a
journal under `files/logic/`.

- **Channel `android`.** Platforms `android-arm64` and `android-x86_64`
  (`schema/dist/dist.fbs`). Desktop launchers reject a pointer with a
  platform they do not know, so Android never shares a desktop channel.
- **Build-time settings** (the same ones the desktop launcher uses):
  `XLQY_LAUNCHER_ROOT_KEYS` (trusted root public keys),
  `XLQY_DEFAULT_BASE_URL` (primary mirror) and optional
  `XLQY_DEFAULT_BACKUP_BASE_URL`. `scripts/build-release-apk.sh` refuses to
  run without the first two and `XLQY_LOGIC_SEQ`. Real values live in the
  private ops config, never in the repository.
- **APK compatibility.** `xlqy-update.cfg` in the APK records `shell=` (the
  shell build, `ANDROID_SHELL` in `scripts/pack-apk.mjs`) and `logic_seq=`
  (the logic build the APK carries). A bundle's
  `min_launcher_build_seq` means "oldest APK shell it runs on". A newer
  bundle for a newer shell reports `apk_too_old`, and the phone keeps its
  logic. Bump `ANDROID_SHELL` whenever the shell changes in a way the logic
  depends on (Godot version, activity, Boot, assets).
- **Decision.** A version newer than the running one and not in `bad` is
  downloaded and installed, then made `seq` in the boot record; the running
  version becomes the fallback. An installed version that was never started
  is only activated. The installer keeps only the newest two versions, so
  after a rollback the bad version is first retired from its state: the
  running version then stays as the next install's fallback.
- **Two writers.** The update thread and the main thread (the first
  snapshot) both change the boot record; each change is one locked
  load-change-save.
- **Screens.** The check runs behind the current screen, so a slow or
  failed check never hides the login. A download at the pregame screens
  shows the 「正在更新游戏」 card with progress; when it is installed the app
  restarts itself 1.2 s later (a loaded library cannot be unloaded, so a new
  process loads the update). Godot strips command-line parameters from
  intents to an exported activity, so `MainActivity` restarts with its own
  launch extras, which `getCommandLine()` turns back into the same
  parameters (the E2E port and server in debug builds). During play the download finishes silently and
  the next start loads it. When the server rejects the client version and
  no update can be installed, the outdated screen also offers manual
  installation over the existing APK (suite 15).
- **Retry.** Login and the outdated screen show classified failures with
  recovery steps. Raw network errors and local paths stay out of the UI.
  「重新检测」 checks the signed channel again with a fresh progress tracker
  and reuses verified files. Only the outdated screen also probes the game
  server. Checks, downloads and pending restarts reject duplicate requests.
  A failed boot remains blocked while a later build can still install.
- **Status.** The debug E2E `/health` reports `logicSeq` (running logic
  build) and `logicUpdate` (`off`, `checking`, `downloading`, `latest`,
  `ready`, `apk_too_old`, `rolled_back`, `failed`).

### 13.3 Publishing a logic update

```sh
sh scripts/prepare-godot-android.sh                 # library for both ABIs + scripts
sh scripts/build-logic-bundle.sh arm64-v8a <tree-arm64>
sh scripts/build-logic-bundle.sh x86_64    <tree-x86_64>
xlqy-dist build --store <store> --product game --platform android-arm64 \
  --version <v> --build-seq <N> --input =<tree-arm64> --min-launcher-build-seq <shell>
xlqy-dist build ... --platform android-x86_64 ... --input =<tree-x86_64> ...
xlqy-dist sign --store <store> <store>/pending/game-android-*-<N>.xrm
xlqy-dist channel --store <store> --channel android \
  --set game/android-arm64=<N> --set game/android-x86_64=<N>
xlqy-dist assemble --store <store> --out <site>   # then verify and upload as for desktop
```

The bundle must be built from the same Godot version as the APK's engine.
An APK built at logic build `N` sets `XLQY_LOGIC_SEQ=N`, so a fresh install
does not download what it already carries.

**Players need one more APK install:** the first APK with `Boot.gd`. Older
APKs load the library from inside the APK and cannot take a logic update.

**The item catalogue is not in the bundle.** It is in the APK's asset packs, so
after a data change a phone that only takes logic updates names an old one at
login and the server sends its own (about 0.5 MB on the wire). Since logic
build 59 the phone keeps what it receives (`src/catalogue_memory.rs`):
`files/catalogue-<locale>.bin` (`offline-` in front for 单机版), the same record
as the web client's, written by its own thread to a `.part` file, flushed and
renamed. The next login names it. A record that is damaged, above 8 MiB or
older than the APK's catalogue is deleted and the APK's own is named; when the
server has yet another one, it sends it, as before.

### 13.4 Tests

- `cargo test --release -p xlqy-godot` (`logic_update/tests.rs`): the boot
  record format and rollback rules, the update decision, and installs from
  a real signed `file://` site: install and activate, already running, a bad
  version never reinstalled, the running version kept through the install
  after a rollback, `apk_too_old`, an unreachable mirror and a site signed
  by another root. Retry tests cover interrupted transfers, duplicate
  requests, error redaction and recovery with a newer signed build.
- `godot --headless --path mobile/godot --script ../test/update_actions.gd`
  exercises the update controls with simulated bridge snapshots.
- `mobile/test/pack`: the APK records its shell and logic build.
- **Suite 33** (`33_catalogue_memory.e2e.test.ts`) counts the bytes of each
  connection to a server with other data: the catalogue comes once, not at the
  next logins and reconnects; damaged files, both languages, and a server that
  goes back to the old data.
- **Suite 16** (`16_logic_update.e2e.test.ts`): the E2E APK trusts a test
  root key (generated by `scripts/build-e2e-apk.sh` under
  `~/.cache/xlqy/e2e-logic-keys`, `XLQY_E2E_LOGIC_KEYS`) and updates from
  `http://127.0.0.1:17640/`, which `test/e2e/logic_mirror.ts` serves on the
  host and forwards with `adb reverse`. The mirror builds real sites with
  `xlqy-dist` and `scripts/build-logic-bundle.sh`. TC-16.1 publishes build 2:
  the app installs it, restarts itself, runs build 2 and logs in. TC-16.2
  publishes build 3 with a library that cannot load: the app installs it,
  restarts, marks 3 bad, falls back to 2 and does not install 3 again.
  TC-16.3 publishes build 4 for the next `ANDROID_SHELL`: the app reports
  `apk_too_old` and stays on 2. TC-16.4 leaves an update in the app that is
  not newer than the APK's logic: Boot forgets it and runs the APK's logic.
  TC-16.5 then publishes build 5, which installs as usual. TC-16.6 takes
  the test mirror offline, verifies the network error and taps 「重新检测」
  after publishing build 6 to verify the install and restart.
  The E2E build has no backup mirror, so no suite ever reaches a real host.
  Godot's Android export plugin stops the adb server when it exits, which
  drops every port reverse, so the mirror builds its bundle before it
  forwards its port and forwards again after each publish. A USB phone
  reconnects to the restarted adb server a moment later than an emulator,
  so the mirror waits for the device (`adb wait-for-device`) before it
  forwards.

## 14. Wider view, round skill wheel, movable keys (2026-12-10)

The owner asked for smaller characters with a wider view, a round skill
wheel in the bottom-right corner, and (if the work was reasonable) keys the
player can move.

### 14.1 World scale

- `map_view::PHONE_WORLD_SCALE` (0.75) multiplies the crop-to-fill scale of
  the whole world layer: map, objects, actors, effects, overhead names and
  bars. The 画面缩放 setting (50–100%, default 70%) and pinch (0.5–2.0) still
  apply on top. At the default a 20:9 phone shows about 1520x690 world
  pixels instead of 1140x510, and characters are drawn a quarter smaller.
- The HUD is Godot `Control`s on their own canvas and keeps its size and
  touch targets.
- Drawing and tap picking both go through `ViewGeometry::world_to_screen`
  and its exact inverse `screen_to_world`. A unit test checks the round trip
  at 50%–200%.
- An actor's tap box never gets narrower than `MIN_ACTOR_TAP_PX` (44 canvas
  pixels, about 5 mm) on each side of its feet, so small actors stay easy to
  pick.
- Ground taps still do not walk on the phone (§12.4). Tap-to-walk on the
  九州舆图 sheet is in map coordinates and does not depend on the zoom.
- The texture budget grows from 128 to 192 MiB, because about 1.8x the
  world area is on screen.
- At 50% the view is about 2130 world pixels wide, a little wider than the
  server's 1024-pixel sight radius on each side. Actors can appear a short
  way inside the left and right edges.
- The render report now also gives `canvasWidth`/`canvasHeight`,
  `camera.phone_world_scale`, and each entity's drawn canvas position
  (`view_x`, `view_y`). The older `screen_x`/`screen_y` (world offset from
  the camera) are unchanged.

### 14.2 Skill wheel

- `SkillWheel.gd` places one 132 px round 攻击 key in the corner. The four
  skill keys of the current page sit on a 166 px arc around it, from due
  left to straight up. ⇄ (换目标) and the 1/2 page key are smaller round
  keys on an outer arc.
- Quick items and the 拾取/对话 buttons keep their own places, clear of
  the arcs.
- `RoundButton.gd` draws the round face, the icon, a rim and the text, and
  only takes touches inside the circle.
- A cooldown is a dark pie that shrinks clockwise until it reaches
  12 o'clock. Its length comes from `quickSkills[i].cd`/`cdMax`, which are
  whole seconds. The countdown runs locally and is re-anchored only when
  the server's value differs by a second or more.

### 14.3 Layout editor (自定义按键布局)

- To start, open 系统设置 and tap 调整按键位置. A dimmed overlay outlines every
  movable key: the joystick, 骑乘/挂机, the quick items, 拾取/对话, 攻击, the
  four skill keys, ⇄ and the page key.
- Drag a key to move it. Keys are kept on screen.
- 保存 writes each key's offset from its built-in place to
  `user://hud_layout.cfg` on the device.
- 取消 or Back drops the changes.
- 恢复默认 (in the editor) and 恢复默认布局 (in 系统设置) put every key back. The
  settings button also deletes the file.
- Offsets are relative to the default places, so a later HUD change still
  starts from its own default.

### 14.4 Tests

Suite 17 (`17_world_zoom_skill_wheel_and_layout.e2e.test.ts`) does the
following:

- Checks the drawn scale (crop-to-fill × 0.75 × zoom).
- Taps the drawn 赤血蝶 at 50%, 70% and 100%, and checks that each tap
  selects it.
- Checks that the five round keys are round and that the skill keys sit on
  one arc.
- Casts the 30 s 青龙气 and checks its cooldown.
- Drags 攻击 in the editor and saves. Checks that the file is written and
  that the key stays in its new place after an app restart.
- Checks that Back cancels a drag and that 恢复默认布局 puts the key back.

`XLQY_E2E_SHOTS=<dir>` also saves screenshots.

## 15. 单机版: single player on the phone (2026-12-11)

The owner asked for it: 「安卓版支持单机」. The login screen has the same
联网版 / 单机版 switch as the desktop client: a dim 「当前：联网版」 and a
small 「单机版」 button. 单机版 runs the game server inside the app and
plays without any network. It is the desktop shell's offline mode
(`--desktop-local --strict-accounts`) on the phone: the same login,
registration and character screens, against a local server.

### 15.1 Design

| Part | Where | Why |
|---|---|---|
| Server | linked into `libxlqy_godot.so` (`xlqy3_server::embedded`, cargo feature `offline_server` of `xlqy-godot`, on for the Android builds) | Android 10+ does not run executables from app data (W^X), and a logic update (§13) replaces one library: the offline server is always updated with the client, so the two always speak the same protocol |
| Socket | `ws://127.0.0.1:<ephemeral port>/ws`, loopback only | the normal client transport, no special path |
| Data | `assets/xlqy-offline-data.tgz` (stored, already gzip) + `xlqy-offline-data.hash` in the APK; unpacked once to `files/offline/data-<hash>/` | the server reads plain files; the hash only changes with `data/` |
| Save | `files/offline/save.sqlite3`, one per device | the desktop's SQLite save |
| Log | `files/offline/server.log` (truncated on each start) | `adb shell run-as <pkg> cat files/offline/server.log` |

`xlqy3_server::embedded::EmbeddedServer::start` binds `127.0.0.1:0`,
then loads the world on its own Tokio runtime (3 worker threads, the
server's 16 MiB stacks) and reports `Loading → Ready`. `flush()` makes
every connected session write what its disconnect save would write now and
stay in the game (`session::checkpoint`, a new per-session event lane), then
waits for the storage mirror. `shutdown()` asks every session to save and
leave (the dedicated server's graceful restart), stops the listener and
flushes, like the desktop child's exit-0 protocol.

The client side is `client/crates/godot-client/src/offline/` (phases
`off → extracting → starting → ready`, or `failed`, `stopping`):

- The library is built against the content hash of `data/`
  (`XLQY_OFFLINE_DATA_HASH`, `mobile/scripts/offline-data-hash.sh`). It
  takes the running logic version's `offline-data.tgz` first, then the
  APK's, and only one whose hash matches. Any other data is refused with
  「单机版数据与当前游戏程序的版本不一致……请安装最新的完整版安装包」.
- `mobile/scripts/build-logic-bundle.sh` puts the same archive and hash
  into every logic bundle (`offline-data.tgz`, `offline-data.hash`), so an
  updated server never runs on the APK's older data. This adds about 16 MB
  to each bundle download. Follow-up: leave the archive out when its hash
  equals the one of the APKs in the field.
- The unpack writes `data-<hash>.partial/` and renames it when complete;
  other `data-*` folders are deleted.

### 15.2 Lifecycle

- **Mode.** The choice is kept in `files/play-mode.txt` and restored at the
  next start. 单机版 keeps its own remembered account and resume token
  (`offline-remembered-account.txt`, `offline-stored-login.txt`): the local
  server's accounts are not the public server's.
- **Start.** Choosing 单机版 (or starting in it) shows a 单机版 card
  (`offline.panel`) with the unpack percentage, then 「正在启动单机服务器」,
  until the server is ready; then the login form. A failure shows the
  reason with 「重试」 and 「切换到联网版」.
- **Version gate.** In 单机版 the gate is settled at once: the local server
  is this library's own, so an outdated public server or no network never
  blocks offline play. The outdated screen also has 「进入单机版」. The
  logic updater still checks in the background and stays silent without
  network.
- **Background.** `NOTIFICATION_APPLICATION_PAUSED` →
  `bridge.set_app_paused(true)` → `flush()` (blocks at most 3 s; it takes a
  few milliseconds). The OS may kill the process at any time after that.
- **Quit.** Back on the login screen, the window close request and the
  logic-update restart call `bridge.prepare_quit()`: close the socket, save
  every session and stop the server (at most 15 s). The bridge's
  `exit_tree` does the same if the tree goes away another way. Before this
  change Back on the login screen did nothing (the key event marked the
  frame and the GO_BACK notification then returned early); it now leaves
  the app, as intended. In the world a stray Back still never quits.
- **Back to 联网版.** The socket is closed, the server stops on a
  background thread, the version gate probes the public server again.

### 15.3 Sizes and speed (Pixel 10a)

Measured by suite 18 on the Pixel 10a (E2E build, both ABIs):

| What | Before | With 单机版 |
|---|---|---|
| E2E APK | 1 249.7 MB | 1 311.6 MB (+61.9 MB) |
| `libxlqy_godot.so` arm64-v8a (stripped) | 18.7 MB | 40.5 MB (+21.8 MB) |
| `libxlqy_godot.so` x86_64 (stripped) | 20.3 MB | 44.3 MB (+24.0 MB) |
| `xlqy-offline-data.tgz` (gzip -9 of `data/`, 1 732 files) | – | 16.0 MB |
| Unpacked data (`files/offline/data-<hash>/`) | – | 154 MB |

| Step | Time |
|---|---|
| First 单机版 start: unpack | 0.46–0.48 s (native), 0.75–0.9 s as the test sees it |
| Server load to ready | 1.2–1.5 s |
| Switch tap → login form, first start | 2.0–2.2 s |
| App start in 单机版 → login form (warm) | 4.6–4.9 s |
| Enter 杭州城 after creating a character | 1.1–1.6 s to the drawn scene |
| Save on pause (`flush`) | 10 ms |
| Save and stop on quit | 0.37–0.46 s |

The server's memory: on the login screen the app's PSS is 477 MB in
联网版 and 847 MB once the 单机版 server is ready, so the loaded world adds
about 370 MB (the spike's separate server process had an RSS of about
420 MB). While playing (whole app, 5 s samples): PSS 1.10–1.29 GB, CPU 79–89 % of
one core in total, of which the server's threads (`xlqy-solo-*`) use
3–10 % (the spike's separate server process used about 14 %). Over a
130 s soak in 杭州城 the server logged no slow world hold; its peak hold
per minute was 29–35 ms (the ten-second NPC lifecycle pass, §15.4).

The cold build of the E2E APK (host library, both Android libraries with
the server, Gradle) took 1 115 s on the Mac; rebuilding after a script-only
change took 111 s.

### 15.4 The world tick on a phone

The spike showed `owner held its state too long ... what="tick"
held_ms≈100-114` about once a second: the 1 Hz decision pass. A host
profile (`sample`, idle server, no players) showed where it went:

- a deep copy of the whole skill catalogue at the start of every pass
  (`w.data.skills.clone()`), about a quarter of it;
- every per-second step scanning all ~67 000 NPCs of all 92 maps (pet AI
  target lists, target upkeep, death cleanup), although no player was on
  91 of the maps.

Both are fixed: the pass borrows the shared data, the pet/summon AI returns
early on maps without an owned pet or summon, and a map without players
whose last pass left nothing to do (no NPC with active AI, a target, a
pending death cleanup or an owner; no NPC route) skips the per-second
steps. The ten-second lifecycle pass still runs on every map and checks
again, so a change made by anything else (a respawn, a minute event) is
picked up within ten seconds, while nobody is there to see it. On the Mac
the idle tick went from about 16 ms to about 3.5 ms of world time per
second; the remaining hold is mostly the ten-second lifecycle pass.

### 15.5 Tests

- Server: `embedded::tests` (missing data fails without hanging; the real
  `data/` serves, flushes and stops cleanly) and
  `ws::checkpoint_ws_tests` (a checkpoint saves a live session that stays
  in the game; its later disconnect save still commits; no sessions, no
  saves). The whole server library suite passes.
- Client: `offline::tests` (archive choice, mismatch message, hash file
  check, play mode file).
- Device: suite 18 (`18_offline_single_player.e2e.test.ts`) runs with no
  host server and no reversed port (`harness.start({ noHostServer: true })`):
  fresh install → 单机版 switch → unpack → register, create, enter 杭州城 →
  walk → kill the nearest monster → Home (pause save) and a force-stop →
  restart, log in, same map and position → walk, return to login, Back
  quits (the server log shows the clean stop) → restart, same position.
  It clears the app's data at the end so the other suites start in
  联网版.

## 16. Heads in the NPC dialogue (2026-12-13)

The owner asked for it: 「安卓游戏对话要有人头像」. The dialogue card shows the
speaker's head at its left, as the desktop client and the source do.

- **Which head.** The server resolves it (`DialoguePresentation`): an NPC
  line names its own head, a player's line (主角, choices included) uses the
  player's chosen head for their sex. The phone looks the path up in the same
  379-head table as the desktop (`dialogue_projection.rs`). A player's line is
  now also headed with the player's name instead of the word 主角.
- **No head.** Input boxes and choice tables never have one, and a path that
  is not in the source art has none. Those cards keep the old layout, without
  an empty slot. The same holds if an image cannot be read.
- **Layout.** The 128×160 source bust is drawn at 256×320 canvas pixels and
  stands on the card's bottom edge, always on the left (the source has no
  right side, and every head is a single frame). The card is 1080 wide instead
  of 980, less if a cutout needs the room, so a line keeps about 26
  characters as in the source. Long choice labels wrap. A card that needs more
  room grows upward.
- **No flicker.** The slot has its size before the image is decoded, and the
  last head is kept, so the next line of the same speaker shows it in its
  first frame.
- **Package size.** The heads were already in the asset packs
  (`ui/dialogue/heads`, 4.5 MB); nothing is added.

Tests: `dialogue_projection_tests.rs` (mapping, names, change detection; an
ignored one decodes every head from the APK named by `XLQY_TEST_APK`), and
suite 06, which checks an NPC's, a heroine's and a hero's head on the device:
the image is loaded, on screen, over half the screen high, and covers no text,
button or input. `XLQY_E2E_SHOTS=<dir>` saves screenshots.

## 17. 仙侣助手 for touch (2026-12-13)

The owner asked for every desktop setting on the phone, in a layout made for a
thumb. `AssistantSheet.gd` replaces the old three-column panel.

- **Layout.** Categories on the left, one page of large controls on the right:
  挂机, 吃药, 打坐防护, 技能, 过滤, 喊话, 兑换学艺, 物品, 任务, 统计. The header
  always shows the state and one 开始/停止 button.
- **Saving (2026-12-16, as on the desktop).** A control writes one absolute value
  with `assistant_set <path>` (`assistant_commands.rs` lists the paths) into the
  shared `AssistantConfigEditor` and sends nothing. 应用设置 sends the draft,
  放弃改动 goes back to the last applied settings, and a start runs the last
  applied settings. The desktop keeps an unapplied draft when its window closes;
  a phone player leaves by accident more easily, so ✕ and Back ask: 应用设置,
  放弃改动 or 先留着. An edit made while a save is under way is held until the
  answer. A refused save shows its reason and 再试一次.
- **Starting.** `assistant_projection.rs` asks the desktop's own rule
  (`assistant_window/run.rs`) whether 开始挂机 works now. If not, the key is off
  and the reason stands below the header.
- **Settings file.** 保存到文件 and 从文件读取 write and read the desktop's
  `config.cfg` (`assistant_window/file_text.rs`, shared) through Android's own
  file page. The player picks one file there, so the app needs no permission.
- **Numbers.** − and + step through the desktop's choices; the value opens the
  whole list and a field for any other number.
- **Filters.** One name per chip. Nearby monsters, herbs, ore and loot are
  offered as names to tap, because the server matches whole names only. An
  enabled filter with an empty list is called out: it matches nothing.
- **Conflict and old rules.** A change from another device shows 重新载入.
  Filter rules from an old version stop every save, so each group can be read
  and discarded.
- **Redraws.** Statistics arrive twice a second while running. They go into the
  live labels; the page is rebuilt only when something it shows has changed, it
  keeps its scroll position, and it waits while a text field has the focus.

Not changed: 打坐 still ends only when every pool is full, as in the source.

Tests: `assistant_commands_tests.rs`, and suites 11, 13 and 14 on the device.

## 18. The main screen and item text match the desktop (2026-12-13)

The owner listed things the phone did not show (pet loyalty, elements, how much
experience a kill gave) and asked for an item-by-item comparison with the
desktop. The main screen and the windows were then filled in from that list.

- **Main screen.** The snapshot section `hud` (`hud_projection.rs`) is rebuilt
  every 200 ms and drives three scripts: `HudStatus.gd` (numbered bars, buffs
  with their countdown, pet, team), `HudLog.gd` (chat, system and GM lines in
  the desktop colours) and `HudTracker.gd` (tracked tasks beside the minimap).
- **Experience.** A kill shows its floating number from 1 point up, and the
  system log writes the amount. The desktop keeps its own 1000-point minimum
  for the log line; `set_exp_line_minimum` is the one setting that differs.
- **Item and skill text has one source.** `details_projection/` sends the
  lines of `item_hint` and `skill_hint` with their colours. The phone composes
  no stat lines of its own, so a new stat appears on both clients at once.
- **No hover on a phone.** `HintCard.gd` opens the same lines after a 0.4 s
  press in the shop, storage, trade and stall lists, where a tap already acts.
- **Kind is not slot.** `ItemInstance::equip_slot` of a bag item is its kind
  (0–8); the equip array has ten slots because of the second ring. Comparisons
  go through `EquipSlot::first_for_kind`.
- **神兵工坊** has 升级 and 锻造神器 (`SecondarySheets.gd` `_build_upgrade`):
  before / after values, cost, material source and confirm. The server makes
  the preview only while 欧冶子's window is open, so elsewhere the tab offers
  the walk to him.
- **每日日常** is part of the 日常活动 sheet (`DailySheet.gd`,
  `daily_projection.rs`): 今日, 每日任务, 收购, the week calendar, and the 说明
  pages beside the guides. It projects the desktop panel's own view and sends
  that panel's events; leaving the sheet closes the panel.

## 19. 自动寻路 and 自动任务 (2026-12-13)

Both are client-side and live in `client/crates/godot-client/src/guide/`; the
places, the way and the trip itself are `xlqy_core::wayfinding`, shared with the
quest-text links of the desktop. The
server sees only what a player could do by hand: walking, talking, choosing an
answer, switching the assistant on and off.

- **Where things are.** `core/build_support/guide_places.rs` generates the tables of
  NPCs, monsters, drop sources, gathering nodes and walking portals from `data/`
  at build time. `places.rs` picks the place whose map the quest text names,
  then the fewest maps away, then the closest point. Ferries and paid transport
  are not walking portals: a trip to a place behind one ends beside the boatman
  or coachman with a line that says to talk to them. It never pays or travels.
- **Links in the quest texts.** `wayfinding::links` finds people, monsters, maps
  and `[x,y]` in 任务要求 and 描述; a click walks there (`guide_link`). Suite 31
  plays the desktop's scenarios (`client/test/quest-links-plan.json`), or every
  step of every main quest (`XLQY_QUEST_LINKS_DIR`).
- **A trip** (`Trip`) walks portal by portal and, for a person, opens the
  dialogue on arrival. **A quest run** (`QuestRun`) repeats "next goal": hunt an
  open objective with 仙侣助手, or visit the quest's NPC.
- **The way across a map.** The game's own path finder is capped and stops
  behind a few buildings, so the guide plans over the whole map grid
  (`guide/route.rs`) and asks the game for one short stretch at a time. When
  only a rider gets through (故事老人 and 月老 stand behind a low fence), it
  gets on the horse first; without a horse it says so and stops.
- **Who to visit.** The person comes from the quest's NPC field, else from the
  names marked in the quest text. In 「苦道人的师父弦真」 the first name only
  explains the second one and is tried last.
- **A talk without a word.** Some people move the quest on silently and speak
  only when asked again (弦真), so the guide talks to them once more at once.
- **Monsters without a fixed place.** Most field monsters wander over the whole
  map, but the server keeps them out of the city ground (`city_quad`). The run
  walks from point to point outside the city until one is in view, goes up to
  it, and only then starts 仙侣助手. When none is in view for 12 s, or the
  assistant has fought something else for 25 s, it looks again.
- **Monsters 仙侣助手 leaves alone.** The assistant collects, skins and mines
  before it fights, so ore or herbs next to the monster can lead it away every
  time. After that happened once, the run goes back to the monster, stops the
  assistant and hits the monster itself. The assistant takes over again when
  the monster is dead (it picks up what fell), below half life (it heals),
  after ten seconds without a hit and after a minute. The player's saved
  assistant settings are never changed.
- **捕捉.** A goal whose text says 捕捉 and that names the animal itself is
  caught, not fought: up to it, off the horse, 捕捉宠物. The skill has to be on
  the quick bar (F10 by default); otherwise the player is told so.
- **No progress.** Five minutes of fighting for one goal without any progress
  ends in a question to the player; looking for the monster again does not
  reset the clock.
- **Sequels.** When a quest ends, a new story quest is followed; the daily
  activities, which also appear in the list, are not.
  序言 never leaves the list, so a quest given while the current one has no
  next step is followed too.
  A new quest starts with one more talk with the person who gave it: the
  original scripts put it on the list first and accept it in that talk. After
  the end of a story quest (层次 主线任务) the person is asked once for the next
  part; other quests end there, because repeatable ones would never stop. A
  quest that names nobody goes to the people its text mentions without a mark,
  then to whoever the last talk spoke of, then back to who gave it. On another
  map only a name the talk marks with a colour counts. A step made of other
  quests (洗心先贤: 做十二件好事) stops with the quest's own words.
- **It answers only when there is one way on.** `only_answer` leaves two real
  choices, and any answer that names money, to the player. The guide then waits
  and goes on when the quest has moved.
- **Stopping.** The stick, a tap on the ground, 打坐 and logging out stop it, and
  so does closing a dialogue during 自动任务. It is never resumed after a login.
- **Commands.** `guide_quest`, `guide_quest_go`, `guide_query`, `guide_npc`,
  `guide_monster`, `guide_find`, `guide_search`, `guide_track`, `guide_stop`;
  the state is the snapshot section `guide`.
- **Tests.** `guide/tests.rs`, and on a device
  `test/e2e/19_guided_travel_and_quests.e2e.test.ts`.

The 系统设置 of the phone are now written to `options.ini` in the app's files
directory, in the desktop's format (`xlqy_core::system_settings::prefs`).

Settings, tasks and activity against the desktop (2026-12-16):

- **Switches.** The phone lists only options that do something on it
  (`phone_settings.rs`, `NOT_ON_PHONE`). Left out: 移动关闭窗口 (a window covers
  the stick), 发送错误报告 (the phone sends none), 透明地图 and 透明遮挡 (other
  layouts), and the options the desktop does not use either. The minimap, chat and
  stall-sign switches reach the HUD as `settings.look` and `handle_world_tap`.
- **界面大小** is `content_scale_factor` of the root window: 80%, 90%, 100%.
  `WorldStage` undoes it, so the world keeps its size. The windows fill the screen
  at 100%, so there is no larger step.
- **Language** is kept in `locale.txt`. Nothing chosen means Chinese, whatever
  the phone's language: most of the phone's own text is not translated yet.
- **复制日志** (系统设置 and the login page) copies the last lines of the engine
  and the client (`ClientLog.gd`, `client_log.rs`). Account, password, login token
  and server addresses are taken out; the native tests check that.
- **Back** with nothing open shows the desktop's Esc menu (`ExitMenu.gd`).
- **Dialogue.** ✕ is there only when the open node has an answer that ends it
  (`canClose`): the server waits on a plain choice. A table keeps its columns.
  The text box stops at the server's limit with `PageKit.limit`, like the
  questions of §23.
- **One mechanism with the other windows.** The log and the ranking keep their
  place through `UIKit.kept_scrolls`, the items of 仙侣助手 are
  `HintCard.item_button`, and `MessageStrip` (§25) also shows over the exit menu.
- **界面大小 and taps.** The place of a player menu is in window pixels;
  `PlayerMenu.gd` turns it into the pixels of the scaled interface.
- **Confirmations** come from the shared reducer. Giving up an activity quest
  now asks on both clients through the same event.

## 20. Giving memory back

Pictures, sheets and sounds are decoded again from the APK when needed, so a
cache only holds what is on screen and what was there a moment ago. The rules
are in `memory_reclaim.rs` (tested without a device).

- **What was wrong.** Every actor ever seen kept its last drawn frame
  (`fallback_tex`, outside the texture budget), so memory grew for as long as
  the player travelled. A held frame now goes with its actor.
- **Idle.** A texture nothing asked for during 60 s is dropped, under budget or
  not. The look runs every 5 s.
- **Budgets.** 192 MiB of textures in normal play, 24 MiB of decoded sheets,
  12 MiB of unpacked files, 96 sounds or 12 MiB of them.
- **Short of memory.** Below a tenth of the device's memory (`MemAvailable` in
  `/proc/meminfo`) the texture budget is 96 MiB until an eighth is free again,
  and the decoded sheets and unpacked files are dropped once.
- **Background.** On pause everything the last frame did not show goes at once,
  with the sounds: Android ends the largest background apps first.
- **Never dropped:** a texture used in the last two frames, so the view does not
  blink; with a very full screen the budget is exceeded instead.
- **Measuring.** The E2E render report has `vramBytes` (the cache),
  `engineTextureBytes` (everything the engine holds), `heldPoses`, `lowMemory`
  and `texturesReclaimed`. Suite 20 sends the app to the background and back.
- **Measured on a Pixel 10a.** The first chapter played by 自动任务, 39 minutes:
  the app's total memory went from 0.8 to 1.7 GB and still rose before this
  change; after it, it stayed near 1.0 GB from the second minute on, at the same
  60 frames a second. HOME took graphics memory from 299 to 158 MiB.

## 21. The layout of an idle game

The whole phone UI follows the layout of 《剑侠世界：起源》, a phone game made for
long 挂机. The arrangement is taken over, and since 3.0.5 the finish of the art:
painted keys instead of line drawings. Names, pictures and rules are ours.

- **Screen.** Every element has one edge of the screen:
  - top left: portrait with level, name, 和平/切磋/仇杀, the four bars;
  - under it: effects, **one** current goal with 自动, the folded 日常 list, pet,
    team in two columns;
  - top middle: the target, then the notice 自动战斗中 / 自动任务中 / 自动寻路中 /
    等你来做这一步;
  - top right: clock, place, minimap; left of them a row of icons (排行 市集 商城
    邮件 日常) that the round arrow folds away. Folded, the arrow carries their red
    count;
  - right middle, four round keys: 背包 and 切换 over 手动/自动 and the first quick
    item;
  - bottom right: 攻击 in the corner, the four skills on an arc, then the page key,
    换目标 and 骑乘;
  - bottom left: the stick;
  - bottom middle: five message lines and the chat key;
  - bottom edge: the experience bar over the full width.
- **切换** (the four-leaf key) puts twelve window keys in the place of 攻击 and the
  skills: 角色 武学 任务 助手, 帮派 社交 工坊 百宝囊, 打宝 仙坛 日志 设置. A second tap, Back or opening a
  window brings the skills back.
- **Icons, not words.** Every one of these keys has a painted picture in a metal
  ring, with a small caption (§29).
- **手动 / 自动** shows the state, like the key of the reference: a hand, or a
  screen with ▶ on gold while 仙侣助手 runs. A tap switches. All of these keys can
  be moved in 按键布局.
- **Pet.** Only name, level and life are on the screen; loyalty is in the pet's
  details.
- **Windows** (`UIKit.make_sheet`) take nearly the whole screen. Tabs stand one
  under the other on the left edge (`UIKit.tab_rail`), in the same place in every
  window. The HUD is not drawn behind an open window.
- **角色** is one window with the tabs 背包 and 属性. 背包: what is worn on both sides
  of the hero, the whole bag on the right, its filters down the right edge. A
  picked item takes the hero's place; picking the worn item again brings the
  hero back.
- **武学.** Three skills to a row, so a school fits on one or two screens; a skill
  not learned yet says from which level it can be.
- **仙侣助手** is the desktop's, function for function: the same settings, the same
  fighting. 切换 → 助手 opens its window, and the 手动/自动 key only starts and
  stops it, as 挂机 did before.
- **Not taken over:** recommended maps for 挂机, campfires, daily experience hours
  and offline hours are rules of that game, not layout.

## 22. What a frame costs

Two causes of late frames stay out of sight on a fast computer: much work in one
frame, and many draw calls. The rules that came out of measuring on a Pixel 10a:

- **The minimap** sends its places (346 NPCs in 杭州城, 20 KB) once per map, then
  only the hero, the goal and the moving dots, and only when they changed.
- **Window data on demand.** The sections only a window shows (`LAZY_SECTIONS`:
  bag, tasks, 助手, 工坊, 日常 …) are neither built nor sent while it is closed. The
  delta names the changed ones in `lazy`; `UIKit.arr/dict/has_dict` fetch a stale
  one when a window reads it (`XlqyBridge.section_json`). A new large section that
  no HUD part reads belongs in that list; a HUD part must not read one of them.
- **The HUD** updates the parts whose section is in the delta, and all of it once a
  second.
- **The ground** is painted in blocks of 4×8 tiles, put together on a decoder
  thread (`map_view/ground.rs`): a dozen draw calls in place of 180. Blocks next
  to the view are read ahead.
- **Round keys and the stick** are pictures (`BakedFace.gd`), drawn part by part
  only while held or recovering. A circle, an arc or a line is never joined with
  its neighbours: each is a draw call. How long a picture lives: §32.
- **Bars before names.** The renderer joins neighbours that use the same picture,
  so all life bars come before the first name.
- **Fonts.** The engine's UI font has no Chinese, so it looks for a system font by
  itself, again for each changed text that no font at hand can show: 35 ms every
  time the 对话 key named the next NPC. `SystemGlyphs.gd` loads the phone's
  Chinese (mainland shapes), symbol and emoji fonts once and puts them behind the
  UI font. In a collection the face must be chosen before the data is set.
- **Small allocations** of our library go to mimalloc (`small_alloc.rs`); blocks
  over 4 KB stay with the system, which returns their memory at once.

**Measuring.** On a connected, idle phone with the E2E APK installed:

```bash
cd mobile && XLQY_PERF_OUT=frames.json pnpm exec vitest run --config vitest.perf.config.ts
```

It plays four fixed scenes for 20 s each and writes frame times, the share of each
part, CPU and memory. `late` lists the parts of every frame over 25 ms: start
there. `before_render` without a large `main` is the engine's own layout and text
work. `XLQY_PERF_PROFILE=<dir>` adds a simpleperf recording. While measuring
(`frame_cost.rs`) the test reports are off, because they cost more than the game.

**Measured** (Pixel 10a, frames over 20 ms / over 33 ms in 20 s):

| Scene | Before | After |
|---|---|---|
| standing in 杭州城 | 71 / 11 | 8 / 0 |
| walking | not comparable | 5 / 0 |
| 仙侣助手 fighting | 133 / 17 | 15 / 0 |
| bag open | 70 / 26 | 1 / 0 |

The hero did not really walk in the first measurement; with part of the changes in,
walking still had 37 / 16. One screen of 杭州城 went from 565 to 221 draw calls.

## 23. Bag, warehouse, shops and character follow the desktop (2026-12-16)

The sheets used to build server commands themselves and so missed the desktop's
questions and checks. `bag_shop_commands.rs` now turns each tap into the shared
events of the desktop click; the shared reducer asks, checks and sends.

- **Buying** always asks; selling asks when 卖出物品确认 is on (off by default, as on
  the desktop). `prompt_projection.rs` adds the goods, unit price, total and own
  money to the question. Stackable goods ask for a quantity,
  goods out of sale are disabled, and 藏珍阁 neither buys nor repairs. 出售 sells the
  whole stack, 出售部分 a typed number (split off into a free slot first: the server
  only buys whole stacks); 背包 in the shop opens the bag with the shop
  still open, so its 出售 works, and closing the bag returns to the shop.
- **Moving** (`SlotPick.gd`, verb `move_item`): 移动 in the bag and 选格移动 in the
  warehouse show every slot. The first tap picks up, the second puts down: an empty
  slot takes it, the same goods join, others change places. The five quick items
  work the same way. A plain 存入 or 取出 joins a stack first and says when the other
  side is full.
- **Questions**: 认主 and 拆分 ask, the lock password is typed twice and hidden, and
  a worn pet says it must be taken off before it can be renamed.
- **Reasons**: a skill that takes no point or has no place on the F keys says why.

## 24. 工坊 does what the desktop does (2026-12-16)

The phone asked its own rules what 开始 may do, read a key nobody wrote
(`needsRecipe`) and so refused 认主 炼化 升华 复活 驯化 修理 鉴定 销毁. Now:

- **One set of rules.** `xlqy-core/craft_box` turns taps into moves of the 生活技能
  box: put in, take back (worn gear is worn again), fill in the materials of a
  recipe, start. It uses what the player put in first, then the plainest stack,
  and says in `blocked_reason` why 开始 is off. The bridge only passes taps on.
- **The sheet is the 生活技能 window.** `craft_sheet.rs` keeps it open in the model
  while the sheet shows, so 镶嵌 and 自动强化 live away from 欧冶子 as on the
  desktop. Leaving the sheet waits for the running piece, then empties the box.
- **A button that can do nothing is off and says why.** Away from 欧冶子 the tabs
  强化 升级 锻造神器 洗练 show 前往欧冶子 instead of buttons.
- **Pages:** `CraftSheet.gd` (workshop, 镶嵌, 回收) and `CraftMakePage.gd` (制造).
- **Shared with the bag and shops (§23):** questions go through `build_prompt`,
  `ItemInstance::stacks_with` says which stacks join, and `HintCard.item_button`
  is the item row of both 工坊 lists.
- **Guard.** `gd_keys_tests.rs` reads every `UIKit.s/i/b/f/arr/dict/has_dict(x, "key")`
  of the scripts and fails on a key this crate never writes; the 工坊 pages are
  also checked against the sections of a running snapshot.

E2E: `08_workshop_inlay_refine_recycle_and_craft` (beside 欧冶子) and
`08_life_skill_item_operations` (away from him).

## 25. 销毁, messages over a window, and the player menu

- **销毁** in the bag sends the desktop's item-menu command (`destroy_bag` in
  `bag_shop_commands.rs`, §23), so the question, the rule and the
  refusals are the desktop's. It used to send the cursor drop, which refuses task,
  undroppable and 法器-and-higher items. A 认主 item is refused there and goes
  through the life skill 销毁 (§24). A drop also destroys, so the phone has no
  drop of its own.
- **Messages over a window** (`MessageStrip.gd`). The HUD and its log are hidden
  while a window is open, so a refused tap looked dead. New lines of the same log
  (`hud.log.system`, so the hide options apply) show for 5 s in the free part of
  the window's title row: two lines at most, no touch. `ChatLine.serial` tells
  new lines from old; a refusal repeated within the log's last line gets a new
  serial, so the second tap shows it again. With little room there the strip
  lies over the title too, and never over a key. 聊天 → 系统 follows the same two
  hide options (好友上下线提示, 获得物品提示).
  Suite 21 checks every window and tab for keys under the strip.
- **Shop refusals** never reached any client: the server names no currency when it
  refuses, and the decoder dropped such a result (`decode/shop_entry.rs`).
- **The player menu** (`player_menu.rs`, `PlayerMenu.gd`) is the desktop's model
  and actions. It opens from a tap on a person in the world and from a row of the
  team list. A world tap also picks the target (§27); the menu stays away when that
  person can be attacked (切磋 / 仇杀), keeps a stall, or has a monster or an NPC
  in the same place. 组队 and 邀入队 without a team send 创建 and then the
  invitation: the server handles one connection's commands in order.
- **Scroll positions.** Windows are rebuilt when their data changes.
  `UIKit.kept_scrolls` / `restore_scrolls` keep every list of the same page in
  place; a list that belongs to a choice names it in the meta `scroll_key`.
- **Right after a window closes** the world and the window keys work at once.
  They used to wait for the next snapshot, which is late in a quiet place.

**Suites without a device.** `XLQY_E2E_HEADLESS=1` runs the player under test as a
headless Godot on this host, with taps through the engine's own input. It opens
no window, draws nothing and needs no `assets/`. Its files stay between two starts
(`launchApp` without `clearData`), as on a phone. Use it for windows, messages and
commands (suites 05, 07 to 11, 21 and 22 pass), never in place of a run on a phone.
The checks of 12 and 13 that need pictures or sound are left out there. 16 is
skipped: it needs the APK, and its bundle build stops the machine's adb server. 18 needs
the library with `offline_server`. Other suites that check pictures or sound fail.

```bash
cd mobile && XLQY_E2E_HEADLESS=1 pnpm run test:e2e 05_ 09_
```

`XLQY_E2E_HEADLESS=draw` (macOS) also draws every frame with OpenGL, still without
a window: Godot's `embedded` display. It needs `assets/` (`XLQY_E2E_ASSETS` names
another folder). `hud_watch.gd` reads the picture back twice a second and writes
which keys or maps are a white square; suite 34 needs it.

## 26. Friends, guild, trade, stalls and chat: one set of rules

These pages send the desktop's shared `UiEvent`s wherever the desktop asks,
checks or confirms something. The reducer in `xlqy-core` opens the question,
the phone shows it (`build_prompt` in `UtilitySheets.gd`), and the same reducer
answers it. `social_commands.rs` and `social_prompts.rs` only turn phone verbs into
those events; they hold no rule of their own.

- **Questions.** Guild reasons, notice, rank, title, donation, the stall price
  and the purchase quantity are typed into the question. They use the one
  mechanism of §23: `prompt_projection.rs` adds the `deal` (goods, unit price,
  money) and what the box takes (bytes, digits), and `PromptFacts.gd` shows the
  total and says why an answer is not ready yet. Guild questions name the member,
  and the member is looked up again by name when the answer is sent.
- **Trade.** Leaving the trade page cancels the trade, as closing the window
  does on the desktop. The chat page is the one exception: closing it leads
  back to the trade.
- **Chat.** A line stays in the box until the reducer took it
  (`UiModel::chat_send`); a refusal is shown above the box. A tap on a name
  offers the actions of `chat_player_menu`. Channel switches and colours are the
  desktop's own settings.
- **Inspecting.** 座标, 装备 and 帮派 are answered only for players on the same
  map. Until an answer comes the page says so.
- **Shared with the other windows.** 组队 in the chat menu founds a team like the
  player menu (`player_menu::create_team_first`), item rows are
  `HintCard.item_button`, and lists keep their place through
  `UIKit.kept_scrolls`.
- **Files.** `GuildPage.gd`, `TradePage.gd`, `VendingSheet.gd`, `ChatExtras.gd`,
  `PromptFacts.gd`; shared rows and limited inputs in `PageKit.gd`.


## 27. The world under the finger, and the maps

The phone does what the desktop does with the mouse (`world_click.rs`, the
counterpart of `game_render/input/pointer`):

| Desktop | Phone |
|---|---|
| left click on a monster, NPC, herb, ore, chest, item or corpse | a tap: go there and fight, talk, gather, open, pick up, skin |
| left click on the ground | a tap lets go of the target, ends the fight and tells the pet; it never walks |
| Ctrl+click (强制攻击) | hold 攻击, then tap the place |
| right click (aimed skill) | hold the skill key, then tap the place |
| Alt+click (跳跃) | 跳跃 jumps ahead; held, then a tap: jumps there |
| Shift+click (pet order) | 指挥 (only with a living pet or summon), then tap |

- **Aiming** (`AimPad.gd`). A key held for 0.4 s waits for a place: the next tap on
  the world fires there. Sliding from the key to the place and letting go does the
  same in one move. A second tap on the key, 取消, Back or opening a window gives
  up. The pad covers the screen *behind* the HUD keys, so they keep working.
  `bridge.world_aim(kind, slot, …)` is the only new bridge call.
- **Shared code.** The jump is the desktop's `movement_sync/jump/update.rs` and
  `xlqy_core::jump`; the aimed skill is `right_click/skill.rs`; orders are
  `xlqy_app::companions::pointer_command`. Two phone extras: a jump aimed too far
  lands as far as it can, and a mounted or blocked jump says why (the source is
  silent, which looks like a dead key on a phone).
- **Letting go** sends the Stand that the desktop's walk would send; that is what
  ends a repeating attack on the server. It does not touch a running 仙侣助手.
- **The exit countdown** in PK mode ends on any tap on the world, and on the stick,
  攻击 and 跳跃, which stand for clicks on the world.
- **A tap that acts also stops 自动寻路**, as the 对话 key always did.
- **Closing is not acting.** Back gives up the aiming before anything else; a
  window, a dialogue or a question that comes up ends it too. The tap that closes a
  window or the player menu does nothing in the world (`WorldStage.skip_press`):
  on the desktop a click beside the menu still walks, here it would attack or let go
  of the target.
- **界面大小** shrinks the keys, never the world: a point goes to the bridge in
  window pixels (times `content_scale_factor`), for a tap and for a held key.
- **Minimap** (`MinimapCanvas.gd`): the letters of the corners and 缩放 through the
  desktop's three sizes (`UiModel::minimap_state`). The switches of 系统设置 come
  through `settings.look` like the others. The large map ends above the bag key.
- **Map page**: `BigMapCanvas.gd` marks teammates, shows the coordinates under the
  finger and walks when it is lifted; 世界地图 (`WorldMapCanvas.gd`) marks the region
  (`xlqy_core::world_map_position`, one table for both clients). `x,y` in the search
  box goes through the desktop's 查询NPC坐标. The list shows the same coordinates
  (world / 128, world / 64); it used to show raw world pixels.
- **Status icons** all show, 14 to a row; the strip runs past the column. **Team
  rows** name the profession; the own leader mark is on the hero card.

- **The own pet comes last.** A finger picks the actor whose box centre is nearest,
  but a pet or summon with no use of its own never wins from anyone else there: it
  stands in front of the monster it fights, and took the tap meant for it.

E2E: `22_world_taps_aim_jump_and_maps`, also without a device.

## 28. What only a real phone shows

- **The keyboard** (`KeyboardLift.gd`). The app draws behind Android's keyboard, which
  covers two thirds of a landscape screen. While an input box has the focus, its layer
  moves up just far enough to show the box, the cards around it that fit, and the keys
  right below it. It moves back when the keyboard closes.
- **A long dialogue** scrolls its text. Before, the card grew past the top edge and took
  ✕ 关闭 with it (今日日常 with its list of targets).
- **A quit ends the process; the library stays loaded until then** (`build.rs`
  `-z nodelete`, `on_stage_deinit` in `lib.rs`; they belong together). Godot closes the
  GDExtension when the app quits; threads of it still ran, and the destructors of its
  thread-locals pointed into the closed library, so the process crashed. When that came
  before Android had started the new process, the restart after an update was lost. With
  the library kept, nothing ends the process any more, and Godot cannot start twice in
  one: the next tap on the icon showed a dead screen. So a plain quit saves and calls
  `_exit`; a restart goes through Godot's shutdown, which needs the old process to start
  the new one. The running logic does the quitting: the update *to* the first version
  with this can still end with a closed game, and the next start runs the new one.
- **洗练 says why it is off** (`equipment_refine::roll_blocked`). The server names too few
  stones only after a roll, which the disabled key never sends.
- **The file page of 仙侣助手** answers above its two keys; below them the answer lay
  under the visible part of the page.

E2E, on a device only: `16_logic_update`, `23_keyboard_file_page_clipboard_and_back`.

## 29. The pages of 3.0

**One description, drawn by one script.** 百宝囊, 打宝, 仙坛 and the workshop of 3.0 are
described in Rust (`client/crates/godot-client/src/v3_pages/`): lines, slots, bars and
keys. `V3Page.gd` draws any of them. The numbers come from `xlqy-core`, the same place
the desktop reads, so the phone cannot show another cost or chance than the server uses.
A key names what it does (`v3.<verb>.<arg>`) and is that `V3Action`; a key that cannot
be pressed says why.

**工坊 is the 3.0 workshop.** Its tabs are 强化 镶嵌 附魔 升级 宠骑 提纯 炼丹 修理 制造 回收
说明. The old pages for 洗练 and for forging from pieces are gone with the rules behind
them. The worked item stays where it is: nothing is put in a box, and talking to 欧冶子
no longer takes the weapon off.

**The bag.** 3.0 pieces lie in 百宝囊. Everything that stacks is in the ordinary bag.

**仙侣助手 fetches its settings when the sheet opens**, once, as the desktop does with its
window. The shared window behind the sheet is then opened without asking again, because
the answer replaces every change that is not applied. Changes left with 先留着 are not
fetched over. A change made before the answer waits for it (`HeldEdits`).

**Titles look as on the desktop.** What is drawn when is worked out in one module for both
clients, `client/src/overhead_titles/effects.rs`: the ring under the feet (from 仙 up), the
burst when a title is put on, and how the letters bob and shine. The phone draws it with
`title_view.rs`; `title.gdshader` is the desktop's `v3_title_vfx.wgsl` for Godot. Every
player's title is drawn, not only one's own. A title without its own lettering is plain
text. 称号殿 previews any title, also one the player does not have (预览), on
`TitleStage.gd`. `renderReport().titles` says what is over which head.

**Good pieces have the desktop's light in every slot**: bag, equipment, storage, stalls,
trade, 百宝囊 and the hint card. `slot_aura/grade.rs` says which light a piece has, for
both clients; `item_light.rs` sends it as one number (`light` of an item); `SlotLight.gd`
draws it with `slot_light.gdshader`. All lights turn together.

**A change of the combat power is celebrated as on the desktop**, over every window: the
number rolls up in the middle, a loss is a small red number beside 战力. When it is shown
and how it moves is in `cp_hud/change.rs`, for both clients; `power_view.rs` draws it for
`PowerChange.gd`. Several gains in a short time are one. `renderReport().power` tells what
is shown.

**万兽仙坛 turns the desktop's wheel.** Where the wheel stands, when a card turns and how
the sparks fly is worked out by the desktop's own `gacha_wheel/state.rs`; `looks.rs` holds
the colours and shapes both clients use. `v3_pages/wheel.rs` runs it, and `WheelStage.gd`
draws it. 立即揭晓 skips the turning, a tap turns a card of a ten-fold draw.

**A window the server fills opens with its answer.** Goods of a stall open 摊位 when they
arrive, whatever asked for them: before, a tap on a stall in the world asked and showed
nothing. Goals that run by themselves have no 放弃 (`can_give_up`), as the server refuses it.

E2E: `24_v3_pages` to `30_hud_map_and_shortcuts` and `08_*`, also without a device. Whether the shader draws can only be
seen on a device or an emulator: a run without a device draws nothing.

## 30. Painted keys, frames and large pictures

**Keys.** `KeyPicture.gd` finds the picture of a round key,
`assets/ui/phone-keys/<name>.webp` (192×192, square: the key cuts it round), and
the two rings: `ring`, and `ring-gold` for a key that is on. `<name>` is the name
of the key's line drawing in `Glyph.gd`, or the second argument of `with_glyph`
where two keys share their lines (背包 and 百宝囊, 攻击 and 打宝, 指挥 and 仙坛).

**Without the picture** the key draws its lines as before. That happens with a
logic update: it brings scripts and the library, never pictures, so the scripts
must work on every APK of their shell. 对话 and 拾取 fall back to their signs.

**Frames.** `FrameArt.gd` finds the frames of the screen, `assets/ui/phone-frames/<name>.webp`,
two pixels for each unit: `window`, `panel` and `panel-red`, `minimap`, the three parts of a bar
(`bar-back`, `bar-rim`, and a liquid of each colour), `portrait` and the three parts of the stick.
Corners keep their size and the rest is stretched (`CORNERS`). A frame takes over the room inside
from the plain style box it replaces, so nothing on the screen moves, and without the picture the
plain box stays.

**Window pictures** are looked up twice (`interface_art.rs`): the enlarged copy
`hd/<same name>.webp`, then the small original. Icons of items and skills, heads,
backdrops and quest marks have such copies; the map and the actors do not, because
their places on the screen are cut for the originals.

**Figures before the game** fill the room between the windows. Their enlarged copies are
made 640 pixels high: all pictures of a movement are in memory at once.

**Scaling.** A 144-pixel icon in a 40-pixel box needs its smaller sizes, or its
edges break up. The decoder thread makes them, weighted by alpha, and gives
transparent pixels the colour around them: no dark rim. The main viewport and
`BakedFace` sample with mipmaps; a texture without smaller sizes is drawn as
before.

**Building.** Pictures are never in the repository. After the phone's art folder
is made from the originals:

```bash
python3 tools/web_assets/phone_interface_art.py --assets assets --art <art folder>
```

It copies the enlarged window pictures, `ui/phone-keys` and `ui/phone-frames`, makes the moving
figures smaller (needs Pillow, a few minutes) and stops when one of the groups is missing. They
add about 30 MB to the packs.

## 31. The app icon

The APK shows the picture of `tools/app_icon/README.md`, as an adaptive icon: the
letters lie inside the circle that every mask keeps. The system's start screen
shows the same icon. Its files are not in the repository; `src/main/res` holds the
old emblem for developer builds, the build types put the real icon over it, and a
release build stops without it. A logic update cannot change the icon, a new APK
can.

## 32. A picture lives as long as something shows it

Godot frees a texture when the last reference goes, also while a canvas item still
has a draw command with it. That command then paints a plain white rectangle, until
the item is drawn anew.

On 2026-12-29 players saw the round keys and the plate of the stick turn into white
squares after a long time; a press brought each one back. Only `BakedFace.looks` held
the baked pictures, and at 96 it was emptied. 96 was reached because the name of a
look had the instance id of the icon in it: the texture cache forgets an icon after
60 seconds, so the same skill came back with a new id each time the page of the wheel
was turned.

- **Who draws a picture holds it**, in a member, until the next `_draw`. Each part has
  a `BakedFace` of its own for that (`shown`). `MinimapCanvas`, `BigMapCanvas` and
  `WorldMapCanvas` hold their map: the texture cache drops it after 60 seconds without
  a question, and at once in the background or when the phone is short of memory.
  Nodes and style boxes hold their textures themselves. The world is drawn anew in
  every frame.
- **The name of a look is stable**: the icon's reference, never an id or a number that
  counts. A full cache lets the looks go that were used longest ago.
- **A baked picture is checked** (`is_sound`): the corners are empty and the rest is
  not. A part whose picture fails keeps drawing itself, and after three tries it is
  not baked again.

`mobile/test/pack/held_pictures.test.ts` finds a script that draws a picture nobody
holds. Suite 34 fills the cache on purpose and then plays while `hud_watch.gd` looks for
white squares; `XLQY_KEYS_MINUTES=60` plays for an hour, `XLQY_KEYS_PLAYER=idle` leaves
仙侣助手 alone.

```bash
cd mobile && XLQY_E2E_HEADLESS=draw XLQY_KEYS_MINUTES=60 pnpm run test:e2e 34_
```
