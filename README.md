# ZeroPage OS

English · [简体中文](README.zh-CN.md)

ZeroPage OS is my personal-use fork of [Gh0st OS by therezor](https://github.com/therezor/CardPuterZeroOS) for the M5Stack Cardputer Zero. It starts from Gh0st OS v0.5.2 and brings in selected upstream changes as needed.

The `zeropage` branch contains the ZeroPage development build. See the [handoff](docs/ai/HANDOFF.md) for build and hardware test status and the [update guide](docs/updates.md) for the signed package archive.

## Screenshots and demos

Captured from the ZeroPage OS simulator.

| Chinese launcher | First-boot language selection |
| --- | --- |
| ![The launcher with built-in app names in Simplified Chinese](docs/screenshots/zeropage-launcher-zh.png) | ![First boot offers English and Simplified Chinese](docs/screenshots/zeropage-language.png) |
| **Pinyin input** | **Boot splash** |
| ![Switching to Pinyin, typing nihao, and inserting 你好 in the editor](docs/screenshots/zeropage-pinyin-en.gif) | ![The ZeroPage OS boot splash with an animated progress bar](docs/screenshots/zeropage-boot-en.gif) |

## ZeroPage additions

| Feature | What it does |
| --- | --- |
| English and Simplified Chinese | Choose the display language at first boot or change it in **Settings → System → Language**. The [language packs](#updating-language-packs) can be updated independently. |
| Localized display names | Files can show names such as `下载` for `Downloads`. The directories on disk keep their English names. The launcher uses a Chinese app name when the app supplies one. |
| Chinese pixel text | Compact labels use Ark Pixel at 12 px. Larger text uses the square-pixel Z Labs RoundPix at 16 px. Large headings use integer-scaled pixel glyphs. |
| ZeroPage boot and shutdown screens | A moving indicator loops until setup or the shell takes over at boot, and while the system finishes shutting down or restarting. |
| Offline Simplified Chinese Pinyin | Choose **Full Pinyin** or **Flypy (Double Pinyin)** under **Settings → System → Pinyin scheme**. Full Pinyin also accepts two to four initials, such as `nh` → `你好`. **Ctrl+Space** switches between direct input and the selected scheme in supported fields. Space selects the first candidate, **1–5** select directly, and Esc cancels composition. |
| Alarm | Use the hour and minute wheels to set multiple alarms. Each can sound once, every day, on weekdays or on weekends. Four synthesized ringtones are available. Alarms can ring with the screen off while the OS is running. Available as a standalone package. |

## Updating language packs

ZeroPage OS reads [English](assets/locale/en.tsv) and [Simplified Chinese](assets/locale/zh-CN.tsv) from `/usr/share/gh0st/locale/`. The launcher, built-in apps, first-boot setup, and boot and shutdown screens use the saved language. If a translation is missing, ZeroPage tries English and then the source text.

After installing a ZeroPage build with this support, change the display text in the TSV files. Keep the section, message key, and placeholders. Run `./os/build.sh locales` to validate both packs and create an architecture-independent `gh0st-locales` package in `os/out/locales/`. On the device, install the new package with `sudo apt install ./<package>.deb`. Restart the running apps to pick up the new text. A reboot also refreshes the launcher and all built-in apps.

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

To add Alarm to an existing ZeroPage installation, run `./os/build.sh alarm` and copy the two packages from `os/out/alarm/` to the device. Install the matching Alarm and language packages with APT, then run `systemctl --user enable --now gh0st-alarm.service` as the device user.

## System updates

The development build checks Debian's sources for updates and blocks the upstream Gh0st OS APT archive. ZeroPage system builds use local images until a separate signed feed is ready. The Store uses its own signed app catalog. [Update configuration](docs/updates.md)

## Upstream

The upstream repository is [therezor/CardPuterZeroOS](https://github.com/therezor/CardPuterZeroOS). Upstream release images, documentation, and issue tracking are maintained there.

## Licenses

The Rust code is [MIT](LICENSE), and the upstream panel and virtual framebuffer drivers are GPL-2.0. Inter, JetBrains Mono, Terminus and [Noto Sans SC](https://github.com/notofonts/noto-cjk/releases/tag/Sans2.004) are distributed under the SIL Open Font License. The upstream Lucide icons are ISC, and the Tabler mark is MIT.

[Ark Pixel 12 px](https://github.com/TakWolf/ark-pixel-font/releases/tag/2026.11.10) and [Z Labs RoundPix 16 px](https://github.com/Astro-2539/ZLabs-RoundPix-16px/releases/tag/Build_20260501) are distributed under the SIL Open Font License. [Ark Pixel license](assets/fonts/ArkPixel-OFL.txt) · [Z Labs license](assets/fonts/ZLabsRoundPix-16-OFL.txt)

Chinese region and time-zone names use [Unicode CLDR 48](https://github.com/unicode-org/cldr-json/releases/tag/48.0.0) under the [Unicode License](assets/locale/CLDR-LICENSE.txt).

The lightweight Pinyin implementation uses data adapted from [Rime's simplified Pinyin dictionary](https://github.com/rime/rime-pinyin-simp/tree/0c6861ef7420ee780270ca6d993d18d4101049d0) under the [Apache 2.0 license](assets/ime/LICENSE).
