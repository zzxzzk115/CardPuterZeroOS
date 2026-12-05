# mirui experiment

This draft tries [mirui 0.59.0](https://docs.rs/crate/mirui/0.59.0) on the Cardputer Zero. The launcher passes solid and rounded rectangle fills to the mirui software renderer, which borrows the existing RGB565 canvas. The standalone boot, shutdown and restart splash uses eight retained mirui widgets in a flex row. The logo and text use ZeroPage's installed English and Simplified Chinese packs and pixel fonts.

The experimental build enables Cargo feature `mirui-experiment`. Set `GH0ST_MIRUI=1` on an experimental `gh0st` process to select the alternate renderer. The launcher still uses its existing layout, input and app state. This experiment covers the internal fbdev LCD.

## Cardputer Zero results

The test ran on a Cortex-A53 Compute Module 0 with the internal 320 × 170 RGB565 panel, Linux `6.18.60+rpt-rpi-v8` and the release profile built with Rust 1.98.1. Off-screen tests ran on CPU 2 with the `schedutil` governor, using the device's installed language packs. Each row summarizes two 4,000-frame runs per backend in legacy, mirui, mirui, legacy order.

| Scene | Legacy p50 | mirui p50 | Legacy p95 range | mirui p95 range |
| --- | ---: | ---: | ---: | ---: |
| Launcher list, English | 0.305 ms | 0.470 ms | 0.352–0.375 ms | 0.540–0.541 ms |
| Launcher list, Simplified Chinese | 0.304 ms | 0.469 ms | 0.358–0.374 ms | 0.526–0.556 ms |
| Splash track, English | 0.0058 ms | 0.255 ms | 0.0059 ms | 0.313–0.318 ms |
| Splash track, Simplified Chinese | 0.0058 ms | 0.255 ms | 0.0059 ms | 0.321–0.324 ms |

The launcher used about 54% more process CPU across the measured runs. The retained track added about 0.25 ms per tick with the logo and caption already drawn. Probe peak RSS increased by 320 KiB for the English launcher and about 824 KiB for its English splash. The stripped multicall executable grew from 2,592,944 to 3,675,808 bytes. The splash numbers describe the cost of updating the eight-widget scene and copying the small track back into the ZeroPage canvas.

These measurements support keeping the mirui path opt-in for this draft. They describe this CPU-based integration on the Cardputer Zero.

### LCD timing and tearing

The panel tests measured 160 frames per scene and backend, after 40 warm-up frames. The LCD refresh period was about 19.1 ms. The full-screen pattern changed every row on every measured frame with either renderer.

| Scene | Legacy draw + present p95 | mirui draw + present p95 | Legacy lead + trail sends | mirui lead + trail sends |
| --- | ---: | ---: | ---: | ---: |
| Launcher list | 19.14 ms | 19.14 ms | 129 | 126 |
| Splash track | 19.15 ms | 19.15 ms | 201 | 201 |
| Full-screen bands | 20.89 ms | 20.88 ms | 201 | 201 |

The driver counters include warm-up and framebuffer restoration. The full-screen test records 201 phase-classified sends for each path. The `blind` counter had zero new events in all six runs. Both renderers use the same TE-timed SPI path through the existing `GH0ST_FBIO_PRESENT` ioctl. The timings and counters show no added tearing risk in the tested fbdev path. Present completion reports that the transfer reached the panel. Optical verification of visible tearing still requires a high-speed view of the LCD.

### Rendering checks

The ARM64 UI and shell suites passed all 128 tests. The actual splash command produced two matching eight-frame cycles per backend and language for boot, shutdown and restart. The captions and logo matched the legacy frames pixel for pixel within each language. At LCD resolution, each sampled splash pair differed by 32 pixels inside the track. The sampled launcher pairs differed by 134 pixels out of 54,400 in both languages. The locale checker covered 1,610 entries and 313 Rust sources.

## Reproduce

Use the Rust version in `os/lock.json` and the normal Linux ARM64 build environment. Build the comparable binaries from the same checkout with the feature selected and with Cargo's default features:

```sh
cargo build --locked --release --target aarch64-unknown-linux-musl \
  -p gh0st --features mirui-experiment --bin gh0st
cargo build --locked --release --target aarch64-unknown-linux-musl \
  -p gh0st --bin gh0st
cargo build --locked --release --target aarch64-unknown-linux-musl \
  -p gh0st-shell --features mirui-experiment --example mirui-probe
cargo test --locked --target aarch64-unknown-linux-musl \
  -p gh0st-ui -p gh0st-shell --features gh0st-shell/mirui-experiment --lib
```

Copy the executable probe and `scripts/test-mirui-panel.sh` to a temporary directory on the Cardputer Zero. The same executable selects either backend, so measurements use the same input, fonts, cargo profile and framebuffer geometry. Each run discards 40 warm-up frames and reports wall-clock rendering time, process CPU time and peak resident memory. For an off-screen comparison, repeat with both scene names and both language codes:

```sh
for backend in legacy mirui mirui legacy; do
  taskset -c 2 ./mirui-probe "$backend" launcher zh-CN 4000
done
```

The panel test also reports fbdev flush and present times and samples the SPI driver's TE counters. It runs each renderer on the launcher, the splash and a full-screen stripe pattern. Run it with the launcher at home and any foreground apps closed. The script temporarily pauses the shell, restores the framebuffer, and resumes the shell. A user service timer resumes it if the SSH session drops.

```sh
bash test-mirui-panel.sh ./mirui-probe
```

See [the panel driver](panel-driver.md) for how native scan order, the TE line and the present ioctl coordinate SPI sends with the LCD refresh. A high-speed recording of the physical panel can distinguish a visible seam from rendering changes in the software snapshot.
