# 电脑版：显卡或网页出错后自己恢复

代码：`desktop/electron/graphics_recovery.js`（规则，不依赖 Electron）、`main.js`（动作）、
`desktop/electron/page_hang.js`（网页没有反应）、`desktop/electron/client_files.js`（打开窗口前看文件）、
`desktop/electron/picture_check.js`（窗口只剩一种颜色）、
`client/web/graphics_card.js`（网页发现问题）、`desktop/electron/server_child.js` 的 `chromiumStarted`。

## 问题

游戏画面只有一个 WebGL 画布。画布拿不到画面环境（启动时）或丢了画面环境（游戏中），客户端自己救不回来：
启动时停在启动页，游戏中画面不动。常见原因是 Chromium 的显卡进程退出：驱动出错、驱动更新、显卡被重置。

单机版在 Windows 上还多一个问题：Windows 的子进程会拿到当时所有「可继承」的句柄。
游戏服务和 Chromium 的显卡进程几乎同时启动时，游戏服务会留着显卡进程那根管道的另一头。
显卡进程死了，管道却没断，Chromium 不知道，也不会重启它，画面就一直停住。
所以 Windows 上要等显卡进程和网页进程都起来，才启动游戏服务。

## 做法

网页只写日志，由外壳处理：

| 日志 | 意思 |
| --- | --- |
| `[gpu] no context` | 游戏画布拿不到 WebGL |
| `[gpu] context lost` | 游戏画布丢了 WebGL |
| `… error_handler.rs:… Quitting the application due to … RenderError …` | Bevy 自己停止了画图，例如显存用完。画布的 WebGL 还在，所以没有上一行；不处理的话画面一直是黑的 |

三种都从行首对起，聊天里引用同样的文字没有作用。

外壳依次做：

1. **重新打开页面**，最多 2 次，先等 0.5 秒，再等 3 秒。显卡进程会自己重启。
   登录状态默认会记住，所以在游戏里也能直接回到角色。单机版的游戏服务不停。
2. **换一种画面方式，重新启动游戏**（参数 `--xlqy-graphics=`）。换了以后，每种方式只重新打开页面 1 次。

   | 方式 | 说明 | 实测帧数（上限 60，核显） |
   | --- | --- | --- |
   | 平时 | 显卡画游戏，也画窗口 | 60 |
   | `plain` | 显卡画游戏，不画窗口 | 57 |
   | `software` | 完全不用显卡 | 21 |

   macOS 和 Linux 没有 `plain` 这一步。
3. **弹出说明**：重启电脑、更新驱动、关掉占用显卡的程序、日志在哪里。点「重试」才会从头再来；「打开日志」打开日志所在的文件夹，说明还留着。

不会没完没了：每种方式最多启动一次，后面的方式比前面少，最后一步只等玩家。
两次出错隔了 10 分钟以上，重新打开页面的次数重新算。换过的方式不保存，下次启动仍然先用平时的方式。

Chromium 自己也有限制：两分钟内显卡进程崩溃两次，就不再给网页 WebGL。这会让第 1 步失效，
次数又已经由上面的规则管住，所以用 `app.disableDomainBlockingFor3DAPIs()` 关掉。

每一步都会写进日志（`[shell] graphics: …`）。玩家开着错误报告时也会上报，`kind` 是 `graphics`。
每份报告都带着这台电脑的显卡名（`graphics_cards`）、画游戏的那一块（`drawing_card`）、画面方式和已经运行的分钟数：
报告只带最后 100 行日志，玩了几个小时以后，开头写显卡名的那几行早就不在里面了。

## 网页进程退出

网页进程自己退出（崩溃、内存用完、被别的程序结束）时，窗口还在，是黑的，什么也不说。
外壳收到 `render-process-gone` 后同样重新打开页面，次数和间隔与上面相同。换画面方式帮不上忙，所以次数用完就直接弹出说明。
`kind` 是 `page`。正常关闭（`clean-exit`）不算。

## 网页没有反应

玩家点了游戏，网页很久没有回答，Chromium 会报 `unresponsive`（实测约 15 秒）。再过 20 秒还没有回答，就问玩家「继续等」还是「重新打开游戏」。
选「继续等」，60 秒后再问；网页自己恢复了，问题自动消失。「重新打开游戏」会结束网页进程，然后走上面那条路。

## 窗口只剩一种颜色

以上都没有发现、窗口却一直是一片黑或一片白时，外壳自己看一眼：每 10 秒取游戏画面正中一横一竖两条 8 像素宽的窄条
（`capturePage`，由显卡进程在旁边复制，不经过网页，也不碰游戏画布）。游戏里这两条上总有东西：场景、状态栏、登录画面、加载条。
连续 60 秒都是同一种颜色，再看一次整个画面；还是一种颜色，就上报一次（`kind` 是 `picture`）并问「继续等」还是「重新打开游戏」。
每次打开页面只问一次；画面回来了，问题自动消失。最小化、隐藏、锁屏时不看，自动测试的隐藏窗口也不看。
画面停住不动、但不是一种颜色的情况看不出来。

代价（Apple M4，1024x768，每 0.4 秒看一次，比实际多 25 倍，共 84 次）：游戏的帧没有一帧变慢，一次大约 28 毫秒，都在显卡进程里；
外壳自己只处理约 24 KB。

## 游戏文件缺失

打开窗口之前先看 `index.html` 和它写到的 `.js`、`.wasm` 在不在、是不是空的。少了就直接说明哪个文件坏了，请玩家在启动器里点「验证并修复」。
以前网页缺了只有一个黑窗口：加载条和它的提示都在网页里。

## 手动选择

启动参数 `--xlqy-graphics=plain` 或 `--xlqy-graphics=software` 直接用那种方式，用来帮玩家排查问题。

## 测试

- `cd desktop/electron && pnpm test`：`graphics_recovery.test.js`、`page_hang.test.js`、`client_files.test.js`、`picture_check.test.js`、`crash_report.test.js`、`server_child.test.js`
- `node --test client/web/graphics_card.test.mjs client/web/loading.test.mjs`

## 在 Windows 上测试启动时要注意

通过 SSH 启动的程序没有桌面（session 0）。DirectComposition 被拒绝，建窗口画面也失败，
显卡进程每次启动都会以退出码 34 重启一次，有时网页正好撞上，就停住了。
这不代表玩家的情况：启动测试要用计划任务放到已登录的桌面里跑（`schtasks /it`）。
窗口放到屏幕外时，还要加 `--disable-features=CalculateNativeWinOcclusion`，否则 Windows 当它被挡住，有时不画。
