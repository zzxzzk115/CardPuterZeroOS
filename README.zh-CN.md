# 零页 OS

[English](README.md) · 简体中文

零页 OS 是我为 M5Stack Cardputer Zero 个人使用维护的 fork，上游是 [therezor 的 Gh0st OS](https://github.com/therezor/CardPuterZeroOS)。分支从 Gh0st OS v0.5.2 起步，按需引入上游改动。

`zeropage` 分支包含零页开发版。[交接记录](docs/ai/HANDOFF.md)记录构建和真机验证进度，[更新说明](docs/updates.md)介绍独立签名的软件包仓库。

## 截图与演示

以下画面截自 ZeroPage OS 模拟器。

| 中文启动器 | 首次开机选择语言 |
| --- | --- |
| ![启动器显示简体中文应用名称](docs/screenshots/zeropage-launcher-zh.png) | ![首次启动时可选择英语或简体中文](docs/screenshots/zeropage-language.png) |
| **离线拼音输入** | **开机画面** |
| ![编辑器切换到拼音，输入 nihao 并选词上屏](docs/screenshots/zeropage-pinyin.gif) | ![ZeroPage OS 开机画面和分段进度动画](docs/screenshots/zeropage-boot.gif) |

## 零页新增功能

| 特性 | 用法 |
| --- | --- |
| 英文和简体中文 | 首次开机选择显示语言，也可在 **设置 → 系统 → 语言** 切换。[语言包](#更新语言包)可独立更新。 |
| 本地化显示名称 | 文件管理器可以把 `Downloads` 显示为「下载」，磁盘上的目录仍用英文。应用提供中文名称时，启动器会显示该名称。 |
| 中文像素字 | 顶栏等紧凑标签用方舟像素 12 像素，较大的文字用 Z 工坊 16 像素方形像素版。大标题按整倍数放大点阵字形。 |
| 零页开关机画面 | 加载指示灯循环移动。启动时由设置向导或主屏接管，关机和重启时随系统结束。 |
| 离线简体拼音 | 在 **设置 → 系统 → 拼音方案** 选择全拼或小鹤双拼。全拼也支持两到四个音节的首字母缩写，例如 `nh` →「你好」。在支持的输入框内按 **Ctrl+Space** 在英文直输和所选方案间切换。空格选首项，**1–5** 直接选词，Esc 取消组词。 |
| 闹钟 | 通过时、分滚轮设置多个闹钟，每个可选仅一次、每天、工作日或周末。可试听四款合成铃声。系统运行时，屏幕关闭后仍可响铃。提供独立安装包。 |

## 更新语言包

ZeroPage OS 从 `/usr/share/gh0st/locale/` 读取[英文](assets/locale/en.tsv)和[简体中文](assets/locale/zh-CN.tsv)语言包。启动器、内置应用、首次设置和开关机画面都使用系统保存的显示语言。缺少译文时，系统依次使用英文包和源文案。

先安装支持语言包的 ZeroPage OS 版本。之后修改 TSV 中的显示文字，保留分组、文案键和占位符。运行 `./os/build.sh locales` 会校验两份语言包，并在 `os/out/locales/` 生成与 CPU 架构无关的 `gh0st-locales` 软件包。将它复制到设备上，用 `sudo apt install ./<软件包文件名>.deb` 安装。重新打开应用即可看到新文案。重启设备会同时刷新启动器和所有内置应用。

## 从上游 Gh0st OS v0.6.0 beta 移植

这些功能由上游开发，零页按需移植到 v0.5.2 基线上。详见[上游 v0.6.0 发布页](https://github.com/therezor/CardPuterZeroOS/releases/tag/v0.6.0)和[交接记录中的上游提交](docs/ai/HANDOFF.md#upstream-review)。

| 上游功能 | 在零页中的支持范围 |
| --- | --- |
| 分享已保存的 Wi-Fi | 验证设备密码后，可以显示该网络的二维码。 |
| USB 存储 | 在文件管理器打开 U 盘，拔出前可在其中弹出。设置里可以控制自动挂载。 |
| USB 鼠标 | 支持用鼠标在主页打开条目、操作菜单和滚动。 |
| HDMI 桌面 | 打开「桌面」即可在外接显示器启动 Sway 会话。 |

## 继承自 Gh0st OS v0.5.2

零页继承了 Gh0st OS 的键盘启动器、应用切换、应用沙箱、内置应用和 Cardputer Zero 商店支持。原版截图、快捷键、性能数据和发布说明见 [Gh0st OS v0.5.2 README](https://github.com/therezor/CardPuterZeroOS/tree/v0.5.2) 和[变更日志](CHANGELOG.md)。

零页也保留 v0.5.2 的系统密码弹窗，适用于系统能识别的应用提权请求。其他权限取决于应用及其请求方式。

## 构建

需要 ARM64 Docker 后端和 `jq`。Apple Silicon Mac 可通过 Colima 构建。

```sh
./os/build.sh fetch
./os/build.sh debs
./os/build.sh image release
./os/build.sh check release
```

压缩镜像和校验文件会生成在 `os/out/`。详见[镜像构建指南](docs/image-build.md)和[交接流程](docs/ai/README.md)。USB 刷写模式的步骤参见 [M5Stack 镜像刷写指南](https://docs.m5stack.com/en/compute/cardputerzero/image)。

要在已安装的零页系统中添加闹钟，运行 `./os/build.sh alarm`，把 `os/out/alarm/` 中同一次构建的闹钟包和语言包传到设备。用 APT 安装后，以设备用户运行 `systemctl --user enable --now gh0st-alarm.service`。

## 系统更新

开发版内置更新检查 Debian 源，并屏蔽 Gh0st OS 的 APT 仓库。独立签名源上线前，零页系统版本通过本地镜像分发。商店独立使用签名应用目录。详见[更新机制](docs/updates.md)。

## 上游

上游仓库为 [therezor/CardPuterZeroOS](https://github.com/therezor/CardPuterZeroOS)，原版发布、文档和问题跟踪由上游维护。

## 许可证

Rust 代码采用 [MIT](LICENSE) 许可证。上游面板和虚拟帧缓冲驱动采用 GPL-2.0。Inter、JetBrains Mono、Terminus 和 [Noto Sans SC](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) 采用 SIL Open Font License。上游 Lucide 图标采用 ISC，Tabler 标记采用 MIT。

[方舟像素 12 像素版](https://github.com/TakWolf/ark-pixel-font/releases/tag/2026.11.10)和 [Z 工坊像素圆体 16 像素版](https://github.com/Astro-2539/ZLabs-RoundPix-16px/releases/tag/Build_20260501)均采用 SIL Open Font License。[方舟像素许可证](assets/fonts/ArkPixel-OFL.txt) · [Z 工坊许可证](assets/fonts/ZLabsRoundPix-16-OFL.txt)

中文地区和时区名称来自 [Unicode CLDR 48](https://github.com/unicode-org/cldr-json/releases/tag/48.0.0)，采用 [Unicode License](assets/locale/CLDR-LICENSE.txt)。

轻量拼音使用从 [Rime 袖珍简化字拼音词库](https://github.com/rime/rime-pinyin-simp/tree/0c6861ef7420ee780270ca6d993d18d4101049d0)整理的词库数据，采用 [Apache 2.0 许可证](assets/ime/LICENSE)。
