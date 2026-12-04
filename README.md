# ZeroPage OS

English · [简体中文](README.zh-CN.md)

ZeroPage OS is my personal-use fork of [Gh0st OS by therezor](https://github.com/therezor/CardPuterZeroOS) for the M5Stack Cardputer Zero. It starts from Gh0st OS v0.5.2 and brings in selected upstream changes as needed.

The sections below describe the local development build. The public `zeropage` branch currently contains the Gh0st OS base and the ZeroPage documentation. See the [handoff](docs/ai/HANDOFF.md) for build and hardware test status.

## ZeroPage additions

| Feature | What it does |
| --- | --- |
| English and Simplified Chinese | Choose the display language at first boot or change it in **Settings → System → Language**. |
| Localized display names | Files can show names such as `下载` for `Downloads`. The directories on disk keep their English names. The launcher uses a Chinese app name when the app supplies one. |

## Ported from upstream Gh0st OS v0.6.0 beta

These features were developed upstream and selectively ported to the fork's v0.5.2 base. See the [upstream v0.6.0 release](https://github.com/therezor/CardPuterZeroOS/releases/tag/v0.6.0) and the [handoff's upstream review](docs/ai/HANDOFF.md#upstream-review).

| Upstream feature | Scope in ZeroPage |
| --- | --- |
| Saved Wi-Fi sharing | Show a QR code for a saved Wi-Fi network after confirming your device password. |
| USB storage | Mount a USB drive, open it in Files, and eject it from Files before unplugging. Auto-mount is controlled in Settings. |
| USB mouse | Use a pointer to open items, navigate the home menu, and scroll in the launcher. |
| HDMI desktop | Open **Desktop** to start a Sway session on the external display. |

## Inherited from Gh0st OS v0.5.2

The fork inherits the keyboard-first launcher, app switcher, sandboxing, built-in apps and Cardputer Zero Store support from Gh0st OS. The original screenshots, keyboard shortcuts, benchmarks and release notes are available in the [Gh0st OS v0.5.2 README](https://github.com/therezor/CardPuterZeroOS/tree/v0.5.2) and the [changelog](CHANGELOG.md).

The fork also inherits the v0.5.2 system password prompt for eligible app elevation requests. Other permissions depend on the app and how it requests access.

## Build

The build uses an ARM64 Docker engine and `jq`. On Apple Silicon, the project can be built with Colima.

```sh
./os/build.sh fetch
./os/build.sh debs
./os/build.sh image release
./os/build.sh check release
```

The compressed disk image and its checksum go to `os/out/`. See the [build guide](docs/image-build.md) for details and the [handoff procedure](docs/ai/README.md) for moving work to another environment. [M5Stack's image flashing guide](https://docs.m5stack.com/en/compute/cardputerzero/image) covers USB boot mode.

## Upstream

The upstream repository is [therezor/CardPuterZeroOS](https://github.com/therezor/CardPuterZeroOS). Upstream release images, documentation, and issue tracking are maintained there.

## Licenses

The Rust code is [MIT](LICENSE), and the upstream panel and virtual framebuffer drivers are GPL-2.0. Inter, JetBrains Mono, Terminus and [Noto Sans SC](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) are distributed under the SIL Open Font License. The upstream Lucide icons are ISC, and the Tabler mark is MIT.
