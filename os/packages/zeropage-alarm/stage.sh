#!/bin/bash
set -euo pipefail

dest=$1
install -D -m 755 "$CARGO_TARGET_DIR/aarch64-unknown-linux-musl/release/gh0st-alarm" \
    "$dest/usr/bin/gh0st-alarm"
install -D -m 644 "$SRC/packaging/applications/alarm.desktop" \
    "$dest/usr/share/gh0st/applications/alarm.desktop"
install -d "$dest/usr/share/applications"
ln -s ../gh0st/applications/alarm.desktop "$dest/usr/share/applications/gh0st-alarm.desktop"
