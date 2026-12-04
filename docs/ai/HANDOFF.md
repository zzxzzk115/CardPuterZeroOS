# Current handoff

## Branch and device

- Product name: **ZeroPage OS** in English, **零页 OS** in Simplified Chinese.
- The local branch and GitHub default branch are `zeropage`. The upstream base is `v0.5.2` (`8b946e4`). The remotes are `upstream` at `https://github.com/therezor/CardPuterZeroOS.git` and `origin` at [zzxzzk115/CardPuterZeroOS](https://github.com/zzxzzk115/CardPuterZeroOS).
- The previous branded `Cardputer Zero Personal` image (`gh0st-release-20261203.img.xz`) was built using Colima, written to the device, and reported to boot by the owner. Its root filesystem and original boot files were verified after flashing.

## Current change

- Add English and Simplified Chinese as display languages, with the initial choice persisted through setup and an option under Settings > System. The launcher, setup and common built-in screens have translations. Third-party apps and some deeper screens still display English.
- Keep the English XDG directory names on disk. Files can show localized aliases for standard directories under the user's home. Desktop app entries can provide `Name[zh_CN]` aliases while retaining their launch identity.
- The v0.5.2 app root authorization path stays in place. It can show the system password prompt for a recognized app's supported request and cancel it. Automatic permission prompts for arbitrary system calls are a separate design question.

## Upstream review

- `git fetch upstream --tags` completed. The owner selected saved Wi-Fi sharing, USB storage, USB mouse, and HDMI desktop from the v0.6.0 development history.
- Saved Wi-Fi QR sharing uses `73a54a7` plus the authentication fix `a509ef4`. USB mounting and ejecting use the drive series from `3136c54` through `4c4f25f`, adapted to v0.5.2 interfaces.
- HDMI uses the desktop and Wayland stack from `ebaf4e0` through `9ba76b2`. The image includes the desktop package. The launcher mouse port uses the v0.6.0 input reader and supports selecting and opening home items, menu actions, and scrolling. General pointer forwarding to foreground device apps is pending.

## Verification

- The feature changes are in the local worktree. The public fork has the documentation and base history. Follow the [handoff procedure](README.md) to transfer the local changes before switching environments.
- Colima built the release root filesystem from the selected changes. `./os/build.sh check release` passed with 686 packages and with the existing enabled services unchanged. The root filesystem contains the Noto Sans SC font, the `gh0st-desktop` executable, and the `gh0st-vfb` kernel module.
- `cargo test --locked --offline --workspace --lib --bins` passed in the ARM64 build container. The integration suites `gh0st-settings` (`setup_sim`, `usb`), `gh0st-files` (`drives`, `pick`), `gh0st` (`drives_sim`) and `gh0st-desktop` (`app`) also passed. `setup_sim` runs the English training and the complete Chinese setup flow.
- The local development image is `os/out/gh0st-release-20261204.img.xz` (about 288 MiB). From `os/out`, `shasum -a 256 -c gh0st-release-20261204.sha256` verified the image and its block map.
- The new image has not been flashed. Verify the first-boot screens, Wi-Fi QR sharing, USB storage and mouse, and the HDMI display with actual Cardputer Zero hardware.
