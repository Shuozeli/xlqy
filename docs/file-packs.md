# 从文件安装：素材包、程序、更新

状态：已实现（2026-12-29，启动器 build 16 / 0.5.10 起）。相关：[`installer-launcher-design.md`](installer-launcher-design.md)（内容模型、信任链、安装事务）、
[`offline-bundle.md`](offline-bundle.md)（以前的完整版 zip）。给玩家看的步骤在 [`guide/install-from-file.md`](guide/install-from-file.md)。

## 1. 目的

有的玩家从网上更新很慢，从 QQ 群文件下载却很快。素材几乎不变，程序每次都变，所以分成单独的文件，启动器各自都能读。

| 文件 | 内容 | 谁用 |
| --- | --- | --- |
| `仙侣奇缘3-素材包-<年-月>.xlqy` | 只装着 `content/assets/` 里图片和声音的 blob；Windows 和 Mac 通用。物品目录、清单和地图数据每版都变，不在这里，在程序和更新里 | 新装 |
| `仙侣奇缘3-程序-<版本>-Windows.xlqy`、`-Mac.xlqy` | 签名文件，加上素材包里没有的全部 blob | 新装；旧版本；装坏了 |
| `仙侣奇缘3-更新-<版本>-Windows.xlqy`、`-Mac.xlqy` | 签名文件，加上某个旧版本没有的 blob | 已装那个旧版本 |

素材包的名字不带游戏版本：新版本加了几张图时，新图在程序和更新里，旧素材包继续有效。等新图多了再出新的素材包（`--new-assets`）。

实际大小（3.0.6，测试签名；发布时差几百字节）：

| | 大小 |
| --- | --- |
| 素材包 | 4,033,995,333 字节（3.8 GiB） |
| 程序，Windows | 260 MB |
| 程序，Mac | 208 MB |
| 更新（从 3.0.5），Windows | 40 MB |
| 更新（从 3.0.5），Mac | 35 MB |
| 安装程序 | Windows 8.3 MB，Mac 5.2 MB |

每一版真正变化的是主程序、离线服务器、客户端 WASM 和 1–3 MB 的数据；`content/data` 和素材目录里的清单压缩后约 40 MB，留在程序里，素材包因此不必跟着版本走。

## 2. 格式

```
xlqy-pack 1 <索引长度，10 位数字>\n
kind=assets | program | update\n
platform=any | windows-x64 | macos-arm64\n
version=<文字>\n
file <长度> <名字>\n          每个文件一行，顺序就是数据的顺序
<各个文件的内容，依次相接>
```

名字和站点里的一样：`v1/keys.xsg`、`v1/channels/<channel>.xsg`、`v1/manifests/<sha256>.xsg`、`v1/blobs/<aa>/<sha256>.xblob`。内容也逐字节相同。
整个文件的长度由索引算出，没下完的文件一打开就知道。读写都在 `dist/crates/xlqy-dist-core/src/filepack.rs`。

索引前几行只用来显示文字，不可信。启动器相信的只有两样：用内置 root 公钥验证的签名链，和签名清单里每个 blob 的 SHA-256。
启动器不会运行包里的任何东西；程序文件和下载来的一样，经过同一个安装事务，全部校验后才换上。

## 3. 启动器

`launcher/crates/xlqy-launcher-core/src/filepacks.rs`，界面在 `launcher/crates/xlqy-launcher/src/files.rs`。

1. `open_pack`：能不能读、是不是我们的格式、长度对不对、是不是这个系统的。
2. `prepare`：
   - 选了程序或更新：读它的签名链，取其中最新的版本。
   - 只选了素材包：照平常从网上问最新版本。连不上就请玩家把程序也选上。
   - 算出还需要哪些 blob（已装好的文件、下过的 blob 都不算），分成包里有的和缺的。
   - 缺的先告诉玩家多大，由他选「下载」或「再选一个文件」。
3. `install_prepared`：把包里的 blob 复制进 `staging/blobs` 并核对，其余照常下载；之后的展开、校验、图片转换和切换版本与网络更新是同一段代码。
   取消或断电后，核对过的 blob 留着，下次接着用。

| 情况 | 结果 |
| --- | --- |
| 包比已装的旧 | 什么都不改，告诉玩家 |
| 包就是已装的版本 | 检查全部文件，坏的从包里修 |
| 包比渠道上的旧，但比已装的新 | 可以装（玩家自己选的）；记住的渠道序号不倒退，之后照常更新到最新 |
| 包比渠道上的新 | 可以装，它的签名自己就能证明 |
| 签名不对、索引改过、密钥集比已知的旧 | 拒绝（`Kind::PackFile`），不碰已装的游戏 |
| 某个 blob 坏了 | 好的留下，说出坏的是哪个文件；已装的游戏不变 |

安装程序（Setup）和启动器是同一个程序。它会用旁边的 `.xlqy` 文件；Mac 会把从网上下载的 app 放到别处运行，看不见旁边的文件，所以要在窗口里选。
选了文件时，连不上服务器或者渠道上的启动器比自己旧，Setup 就把自己装成启动器，再由启动器用 `--file` 接着装游戏。浏览器给安装程序加的下载标记（Windows 的 `Zone.Identifier`，macOS 的 `com.apple.quarantine`）会一起带过去，启动器不去掉任何文件的标记；第一次打开时要不要问玩家，由系统决定。

命令行：`xlqy-launcher-cli files --root <目录> --file <包>... [--fetch-missing]`；`cli setup --file <包>...`。

## 4. 制作

签名并生成站点之后：

```sh
launcher/release/make-file-packs.sh --site <站点> --out <新目录> \
  --assets <玩家手里的素材包>  --since-build <上一版的 build> \
  --setup-windows <Setup.exe> --setup-macos <Setup.dmg>
```

- 第一次，或素材变多以后，用 `--new-assets 2026-12` 代替 `--assets`，同时做出新的素材包。
- 只读站点，只用 root 公钥，不签名、不发布。写之前核对每个 blob，站点不完整就停下。
- 单个文件必须小于 4 GiB（FAT32 的 U 盘也放得下）。
- 名字里的版本来自签名清单。

## 5. 安卓

安卓不需要这些文件。APK 已经带全部素材，平常的更新只有逻辑包，几十 MB，从网上下载；素材变了才要新 APK，APK 本来就在群文件里。
如果以后安卓的更新也嫌慢，可以把逻辑包按同样的办法做成一个文件，在登录页选择，用现有的签名校验；现在不做。
