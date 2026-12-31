# 管理命令

在服务器运行时查看和修正角色的物品：不用改代码，不用重启，玩家照常玩。
设计决定见 [design/admin-tool.md](design/admin-tool.md)。

## 打开

默认关闭。启动参数加上：

```bash
server … --admin-socket /run/xlqy-admin/admin.sock
```

- socket 所在的文件夹要先建好，属于运行服务器的用户，权限 `0700`。
  用 systemd 时写 `RuntimeDirectory=xlqy-admin` 和 `RuntimeDirectoryMode=0700`，
  它会自己建。
- 只有运行服务器的用户和 root 能用，没有网络端口。
- 单机版（`--desktop-local`）不能打开。

用的时候告诉它 socket 在哪里，写一次就行：

```bash
export XLQY_ADMIN_SOCKET=/run/xlqy-admin/admin.sock
```

经过 `sudo` 时环境变量会丢，直接写 `server admin --socket /run/xlqy-admin/admin.sock …`。

## 命令

会改数据的命令，不加 `--apply` 只预览：列出谁、改前几个、改后几个。
加上 `--apply --reason "原因"` 才真的改。

```bash
# 查：全服有多少，在谁身上的哪个位置
server admin find 强化宝石

# 看一个角色：等级、战力、钱、装备（不显示账号）
server admin show 角色名

# 删：一个角色的 3 个；不写 --count 就全删；--all 是全服
server admin remove 强化宝石 --character 角色名 --count 3
server admin remove 强化宝石 --all --apply --reason "活动发错了"

# 发：一封带附件的邮件；--all 是所有角色；--title 和 --text 可以不写
server admin give 强化宝石 --count 2 --character 角色名 --apply --reason "补偿掉线"

# 停服更新前在游戏里通知所有人（只通知，不停服）；--cancel 是不停了
server admin restart-notice --in 300
server admin restart-notice --cancel

# 以前改过什么；加编号看那一次每个角色的改前改后
server admin history
server admin history 12

# 撤销第 12 号改动
server admin undo 12 --apply --reason "删错了"
```

物品名打错会提示相近的名字，不会当成 0 个。

## 物品账本：东西从哪里来，到哪里去

```bash
# 一个角色的流水；--item 只看一种，--since / --until 只看一段时间
server admin ledger --character 角色名
server admin ledger --character 角色名 --item 强化宝石 --since 3d
server admin ledger --character 角色名 --since "2026-01-02 20:00" --until "2026-01-02 22:00"

# 只看一种来源：中文名（邮件、交易、击杀……）或其中几个字
server admin ledger --item 强化宝石 --since today --source 邮件

# 一件装备、宠物或坐骑的一生，换过主人也连着；编号是流水里 # 后面的数字
server admin ledger --instance 123

# 一天里谁得到的最多，从哪里来；--day 不写是今天
server admin ledger top --item 强化宝石 --day yesterday --limit 20
```

- 钱和点数也这样查：`--item 仙币`，还有元宝、元神、声望、寻宝积分、文采。
- 每次查询最后都有按来源的合计。
- 时间按服务器的时钟。同一角色、同一物品、同一来源，一分钟之内是一行，写着几次。
- 只读账本文件，不占用游戏线程；查之前会等刚才的存档写完，所以是最新的。
- 开头的「账本开始时已有」是账本第一次见到这个角色时他有的东西。
- **「来源不明」**：东西变了，但没有代码说明原因；后面写着当时刚做完什么。这是要修的漏洞，服务器日志里也有一行警告。
- **「账本缺口」**：账本有一段时间没跟上（崩溃、换过旧版、恢复过备份、忙不过来），数量对，来源不知道。
- 账本在存档旁边：`<存档名>.item_ledger.sqlite3`。保留 90 天，自己删；天数在
  `data/operations/item_ledger.json`，改了要重启。它不在 `admin-backups/` 的备份里，也不要复制到别的机器。

设计见 [design/item-ledger.md](design/item-ledger.md)。

## 停服更新前通知

`restart-notice` 马上通知一次，剩 1 分钟和 10 秒时各再通知一次：系统消息里写还有多久和什么会中断，
聊天框上方固定一行「22:05 服务器更新，会自动重连」。固定的那一行重连以后还在，所以写的是钟点。
中途登录的人也会看到。它**不会停服**，到时间要自己停：

```bash
server admin restart-notice --in 300 && sleep 300 && systemctl restart xlqy-server
```

- 队伍一直记在存档里，停服多久都还在。没上线的队员显示离线，不会离队。新服务器启动 3 分钟后队长还没来，
  队长转给在线的队员。整队 7 天没有人上线才解散。这三个时间在 `data/v3/team.json`，改了要重启；没有这个文件就用上面的数字。
- 正常停服时开着的摊位，摊主在新服务器启动后 3 分钟内登录就自动重新摆上，货、价格和广告不变。
  回来晚了、停服前自己下线的、服务器崩溃的，要自己再点一次开摊。
- 不保留的：副本和通天塔的进度、没完成的交易、
  身上的临时状态、地上的东西、怪和首领的血量。
- 没打完的通天塔、灵兽谷、御风台，付钱的人下次登录时退门票，只退一次；崩溃也退。掉线的人，位置还留着的 60 秒里遇上重启也退。打完了、输了、自己点「退出游戏」、或者掉线超过 60 秒的不退。
- 世界首领和稀有首领按原来的时间刷新，活着的留在原位；停了超过 12 小时才全部重新来过。
- 说了要停、过了时间 5 分钟还没停，它自己作废，不会再提示后来登录的人。
- 文字是固定的，不能自己写；只有能用 socket 的人（运行服务器的用户和 root）能发。
- `server/deploy/online/deploy-online.sh --force` 会自己做这几步；紧急时加 `--no-notice` 马上停。

## 撤销

撤销只反转那一次改动，角色后来得到的经验、钱和东西都不动。每一部分只会撤销一次，
重复执行不会多退或多扣。

- **撤销删除**：物品带着原来的全部属性回到原来的格子；格子被占了就放背包。
  背包也满了，会说明还差几个，腾出位置后再执行一次同样的撤销，只补剩下的。
- **撤销发放**：还没领的邮件直接收回。已经领走的，按名字收回还在的；
  用掉、卖掉、强化过或镶嵌过的收不回，会写明差几个。
- 撤销本身也有编号，但不能再撤销它；要改回去请重新删或发。
- 角色已经删除的部分撤销不了，会列出名字。

## 备份和日志

- 每次真的改之前，先把整个存档备份到存档旁边的 `admin-backups/`
  （例如 `/var/lib/xlqy/admin-backups/before-admin-20260102T030405678Z.sqlite3`，时间是 UTC）。
  备份做不成就什么都不改。只留最近 10 份；想长期保留的请复制到别处。
- 日志在存档里：编号、时间、操作的系统用户、完整命令、原因、每个角色改前改后。
- 用备份恢复要先停服，而且会让所有人都回到那一刻。只想反转一次改动，用 `undo`。

## 换回旧版服务器

没有管理命令的旧服务器能直接打开同一个存档，角色照常登录和存盘，日志原样留着。
换回新版以后 `history` 和 `undo` 照常能用。

**要连 systemd 单元一起换回去。** 旧服务器不认识 `--admin-socket`，带着这个参数会报
`unexpected argument '--admin-socket'` 并拒绝启动，在 `Restart=always` 下会一直重启。
先从 `ExecStart` 去掉这个参数，`systemctl daemon-reload`，再启动旧版。

旧版也不认识物品账本的文件，不会碰它。换回新版以后接着记，旧版期间的变化写成「账本缺口」。

## 要知道的事

- 命令一个接一个执行，第二个会等第一个做完。中途按 Ctrl-C 只是不看结果，
  服务器会把这一次做完；用 `history` 看结果。
- 服务器在执行中途停掉：已经改的角色都有记录，没改的没有动。`history` 会写
  “中途停了，没有做完”，可以照常撤销，或再执行一次剩下的。
- `remove --all` 执行完会再查一遍，告诉你执行时又冒出来几个。
- 不能改等级和属性。
