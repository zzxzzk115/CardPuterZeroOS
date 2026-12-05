#!/bin/bash
set -euo pipefail
dest=$1
install -D -m 755 "$CARGO_TARGET_DIR/aarch64-unknown-linux-musl/release/gh0st-desktop" \
    "$dest/usr/bin/gh0st-desktop"
install -D -m 644 "$SRC/packaging/applications/desktop.desktop" \
    "$dest/usr/share/gh0st/applications/desktop.desktop"
install -d "$dest/usr/share/applications"
ln -s ../gh0st/applications/desktop.desktop "$dest/usr/share/applications/gh0st-desktop.desktop"
# The virtual panels device apps run on, from gh0st-panel-modules: loaded
# at boot while the Desktop is installed.
install -d "$dest/usr/lib/modules-load.d"
echo gh0st-vfb > "$dest/usr/lib/modules-load.d/gh0st-vfb.conf"
# The device's typefaces, for GTK, sway and foot through fontconfig.
install -D -m 644 "$SRC/assets/fonts/Inter.ttf" "$dest/usr/share/fonts/truetype/gh0st/Inter.ttf"
install -D -m 644 "$SRC/assets/fonts/JetBrainsMono.ttf" \
    "$dest/usr/share/fonts/truetype/gh0st/JetBrainsMono.ttf"
# The image keeps only copyright files under /usr/share/doc.
doc="$dest/usr/share/doc/gh0st-desktop"
install -d "$doc"
{
    echo "Inter: SIL Open Font License 1.1"
    echo
    cat "$SRC/assets/fonts/Inter-OFL.txt"
    echo
    echo "JetBrains Mono: SIL Open Font License 1.1"
    echo
    cat "$SRC/assets/fonts/JetBrainsMono-OFL.txt"
} > "$doc/copyright"
