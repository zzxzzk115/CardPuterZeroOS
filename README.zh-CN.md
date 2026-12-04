# 零页 OS

[English](README.md) · 简体中文

零页 OS 是我为 M5Stack Cardputer Zero 个人使用维护的 fork，上游是 [therezor 的 Gh0st OS](https://github.com/therezor/CardPuterZeroOS)。分支从 Gh0st OS v0.5.2 起步，按需引入上游改动。

以下内容介绍本地开发版。公开的 `zeropage` 分支目前包含 Gh0st OS 基线和零页文档。[当前交接记录](docs/ai/HANDOFF.md)记录了构建和真机验证进度。

## 零页新增功能

| 特性 | 用法 |
| --- | --- |
| 英文和简体中文 | 首次开机选择显示语言，也可在 **设置 → 系统 → 语言** 切换。 |
| 本地化显示名称 | 文件管理器可以把 `Downloads` 显示为「下载」，磁盘上的目录仍用英文。应用提供中文名称时，启动器会显示该名称。 |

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

## 上游

上游仓库为 [therezor/CardPuterZeroOS](https://github.com/therezor/CardPuterZeroOS)，原版发布、文档和问题跟踪由上游维护。

## 许可证

Rust 代码采用 [MIT](LICENSE) 许可证。上游面板和虚拟帧缓冲驱动采用 GPL-2.0。Inter、JetBrains Mono、Terminus 和 [Noto Sans SC](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) 采用 SIL Open Font License。上游 Lucide 图标采用 ISC，Tabler 标记采用 MIT。
